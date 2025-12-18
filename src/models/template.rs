use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

use regex::Regex;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::OnceCell;
use tracing::{debug, error, info, trace, warn};

use crate::models::PersistencyError;

/// Regex for matching template variables with named groups
static NAMED_VARS_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\{\{\s*(?<name>.+?)\s*(\|\s*default\('(?<default>[^']*)'\))?\s*\}\})")
        .expect("Named template variable regex should be valid")
});

/// A static collection of templates loaded from a remote source.
///
/// Templates are loaded once at startup and cached in memory. Use `Template::initialize_templates()`
/// during application startup to load the templates asynchronously.
///
/// This static is used for Serde deserialization of Template references in Property objects.
pub(crate) static TEMPLATES: OnceCell<HashMap<String, Arc<RwLock<Template>>>> =
    OnceCell::const_new();

/// A template defines a deployable service configuration.
///
/// Templates specify the instances that make up a service, supports variable substitution using a simple templating
/// syntax with default values.
///
/// # Examples
///
/// ```
/// # use vestacp_lite::models::Template;
/// let template = Template {
///     name: "wordpress".to_string(),
///     description: "WordPress with MySQL".to_string(),
///     instances: vec![],
/// };
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, Default, Eq)]
pub struct Template {
    /// The unique name of the template
    pub name: String,
    /// A human-readable description of what this template provides
    pub description: String,
    /// The list of instances that make up this template
    #[serde(rename = "containers")]
    pub instances: Vec<InstanceTemplate>,
}

impl PartialEq for Template {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl PartialOrd for Template {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Template {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.name.cmp(&other.name)
    }
}

impl Template {
    /// Initialize templates during application startup.
    ///
    /// This method loads templates from the remote source and initializes the global
    /// TEMPLATES static. It should be called once during application startup.
    ///
    /// # Errors
    ///
    /// Returns a `PersistencyError` if the HTTP request fails or the JSON cannot be parsed.
    #[tracing::instrument(level = tracing::Level::DEBUG, ret, err)]
    pub async fn initialize_templates() -> Result<(), PersistencyError> {
        let templates = Self::load_templates().await?;
        let template_map: HashMap<String, Arc<RwLock<Template>>> = templates
            .into_iter()
            .map(|template| (template.name.clone(), Arc::new(RwLock::new(template))))
            .collect();

        // Set will return an error if already initialized, which we'll ignore
        if TEMPLATES.set(template_map).is_err() {
            warn!("Templates were already initialized - ignoring this call");
        }

        info!("Templates initialized successfully");
        Ok(())
    }

    /// Get access to the initialized templates.
    ///
    /// Returns None if templates have not been initialized yet via `initialize_templates()`.
    pub fn get_templates() -> Option<&'static HashMap<String, Arc<RwLock<Template>>>> {
        TEMPLATES.get()
    }

    /// Loads templates from the `VestaCP` templates index.
    ///
    /// By default, templates are loaded from the `VestaCP` templates index. This can be
    /// overridden by setting the `VESTA_TEMPLATES_URL` environment variable.
    ///
    /// # Errors
    ///
    /// Returns a `PersistencyError` if the HTTP request fails or the JSON cannot be parsed.
    #[tracing::instrument(level = tracing::Level::DEBUG, ret, err)]
    pub async fn load_templates() -> Result<Vec<Self>, PersistencyError> {
        const DEFAULT_URL: &str = "https://get.vestacp.com/templates/index.json";
        const ENV_NAME: &str = "VESTA_TEMPLATES_URL";
        let env = std::env::var(ENV_NAME);
        let url = env.unwrap_or_else(|_| {
            warn!(%ENV_NAME, "Environment variable not set, using default URL.");
            DEFAULT_URL.to_string()
        });
        let templates: serde_json::Value = reqwest::get(url).await?.json().await?;
        trace!(?templates);

        let templates: Vec<Self> = serde_json::from_value(templates)?;
        if templates.is_empty() {
            warn!("Templates index loaded successfully but is empty.");
        }
        Ok(templates)
    }
}

/// An instance template defines a single instance within a template.
///
/// Instance templates specify the instance image and provide a URL to download
/// the YAML configuration. The configuration supports variable substitution.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct InstanceTemplate {
    /// The name of the instance within the template
    pub name: String,
    /// The URL to download the YAML configuration from
    pub url: String,
    /// The instance image to use (e.g., "ubuntu:22.04")
    pub image: String,
    /// Cached downloaded template content (not serialized)
    #[serde(skip)]
    pub downloaded_template: Option<String>,
}

#[derive(Debug, Error)]
pub enum InstanceTemplateError {
    #[error(transparent)]
    Download(#[from] reqwest::Error),
    #[error(transparent)]
    Regex(#[from] regex::Error),
    #[error("Error occurred during variable replacement")]
    VariableReplacement(String),
}

impl InstanceTemplate {
    /// Downloads and processes the template with the provided variables.
    ///
    /// This method downloads the YAML configuration from the template URL (if not cached),
    /// then replaces all template variables with the provided values or their defaults.
    ///
    /// # Errors
    ///
    /// Returns an `InstanceTemplateError` if downloading fails, regex compilation fails,
    /// or variable replacement encounters errors.
    #[tracing::instrument(level = tracing::Level::DEBUG, err, skip(self))]
    pub async fn get_ready_template(
        &mut self,
        template_vars: &HashMap<String, String>,
    ) -> Result<String, InstanceTemplateError> {
        let yaml = self.get_set_yaml().await?;
        InstanceTemplate::replace_vars(yaml, template_vars)
            .map_err(InstanceTemplateError::VariableReplacement)
    }

    /// Retrieves the variables defined in the template file.
    ///
    /// Scans the template YAML for variable placeholders and extracts the variable
    /// names and their default values. Variables use the syntax `{{var_name| default('value')}}`.
    ///
    /// This method also caches the downloaded template for future use.
    pub async fn get_vars(
        &mut self,
    ) -> Result<HashMap<String, Option<String>>, InstanceTemplateError> {
        Ok(Self::find_vars(self.get_set_yaml().await?))
    }

    /// Retrieves the variables defined in the template file (blocking version).
    ///
    /// This is a blocking version of `get_vars()` for use in synchronous contexts
    /// like UI event handlers. Prefer the async version when possible.
    ///
    /// # Errors
    ///
    /// Returns an `InstanceTemplateError` if downloading fails.
    pub fn get_vars_blocking(
        &mut self,
    ) -> Result<HashMap<String, Option<String>>, InstanceTemplateError> {
        Ok(Self::find_vars(self.get_set_yaml_blocking()?))
    }

    /// Downloads and caches the YAML template content.
    ///
    /// If the template has already been downloaded, returns the cached version.
    /// Otherwise, downloads it from the URL and caches it for future use.
    ///
    /// # Errors
    ///
    /// Returns a `reqwest::Error` if the HTTP request fails.
    async fn get_set_yaml(&mut self) -> Result<&str, reqwest::Error> {
        if self.downloaded_template.is_none() {
            self.downloaded_template = Some({
                let this = &self;
                debug!("Downloading yaml config");
                // We could just get the bytes, as that is all that is needed to pass to standard input
                // But getting text makes this way more debuggable
                let yaml_config = reqwest::get(&this.url).await?.text().await?;
                trace!(%this.name, %yaml_config, "Downloaded config from template");
                yaml_config
            });
        }
        Ok(self
            .downloaded_template
            .as_ref()
            .expect("We just set it above"))
    }

    /// Downloads and caches the YAML template content (blocking version).
    ///
    /// If the template has already been downloaded, returns the cached version.
    /// Otherwise, downloads it from the URL and caches it for future use.
    ///
    /// This is a blocking version for use in synchronous contexts like UI event handlers.
    /// Prefer the async version when possible.
    ///
    /// # Errors
    ///
    /// Returns a `reqwest::Error` if the HTTP request fails.
    fn get_set_yaml_blocking(&mut self) -> Result<&str, reqwest::Error> {
        if self.downloaded_template.is_none() {
            self.downloaded_template = Some({
                let this = &self;
                debug!("Downloading yaml config");
                // We could just get the bytes, as that is all that is needed to pass to standard input
                // But getting text makes this way more debuggable
                let yaml_config = reqwest::blocking::get(&this.url)?.text()?;
                trace!(%this.name, %yaml_config, "Downloaded config from template");
                yaml_config
            });
        }
        Ok(self
            .downloaded_template
            .as_ref()
            .expect("We just set it above"))
    }

    /// Finds and extracts variables from a template string.
    ///
    /// Searches for variable placeholders in the format `{{variable_name| default('default_value')}}`.
    /// Variables can have optional default values specified.
    ///
    /// # Returns
    ///
    /// A map where keys are variable names and values are their default values
    /// (or `None` if no default is specified).
    ///
    /// # Examples
    ///
    /// ```
    /// # use vestacp_lite::models::InstanceTemplate;
    /// let template = "cpu: {{cpu| default('2')}}\nmemory: {{memory| default('4GB')}}";
    /// let vars = InstanceTemplate::find_vars(template);
    ///
    /// assert_eq!(vars.get("cpu"), Some(&Some("2".to_string())));
    /// assert_eq!(vars.get("memory"), Some(&Some("4GB".to_string())));
    /// ```
    pub fn find_vars(template_content: &str) -> HashMap<String, Option<String>> {
        NAMED_VARS_REGEX
            .captures_iter(template_content)
            .map(|cap| {
                let name = cap.name("name").map_or("", |m| m.as_str()).to_string();
                let default = cap.name("default").map(|m| m.as_str().to_string());
                (name, default)
            })
            .collect()
    }

    /// Replaces variables in a template with provided values or defaults.
    ///
    /// Processes template variables in the format `{{variable_name| default('default_value')}}`
    /// and replaces them with the corresponding values from the provided map, or their
    /// default values if not specified.
    ///
    /// # Errors
    ///
    /// Returns an error string if regex compilation fails or variable replacement encounters issues.
    ///
    /// # Examples
    ///
    /// ```
    /// # use std::collections::HashMap;
    /// # use vestacp_lite::models::InstanceTemplate;
    /// let template = "cpu: {{cpu| default('2')}}\nmemory: {{memory| default('4GB')}}";
    /// let mut vars = HashMap::new();
    /// vars.insert("cpu".to_string(), "4".to_string());
    /// // memory not provided, will use default
    ///
    /// let result = InstanceTemplate::replace_vars(template, &vars).unwrap();
    /// assert_eq!(result, "cpu: 4\nmemory: 4GB");
    /// ```
    fn replace_vars(
        template_content: &str,
        variable_values: &HashMap<String, String>,
    ) -> Result<String, String> {
        let replacer = |caps: &regex::Captures| -> Result<String, String> {
            let Some(binding) = caps.name("name") else {
                error!(?caps, "Variable name not matched.");
                return Err("Variable name not matched.".to_string());
            };

            let value = if let Some(value) = variable_values.get(binding.as_str()) {
                value
            } else {
                let Some(default_value) = caps.name("default") else {
                    error!(
                        ?caps,
                        ?binding,
                        "Default value for variable is not matched."
                    );
                    return Err("Did not match expected default value.".to_string());
                };
                default_value.as_str()
            };

            Ok(value.to_string())
        };

        Self::replace_all(&NAMED_VARS_REGEX, template_content, replacer)
    }
    /// Helper function to replace all matches in a string using a closure.
    ///
    /// This is a generic replacement function that applies a closure to each regex match.
    fn replace_all<E>(
        re: &Regex,
        text_content: &str,
        replacement: impl Fn(&regex::Captures) -> Result<String, E>,
    ) -> Result<String, E> {
        let mut new = String::with_capacity(text_content.len());
        let mut last_match = 0;
        for caps in re.captures_iter(text_content) {
            let m = caps.get(0).unwrap();
            tracing::trace!(?m, "Found line match");
            new.push_str(&text_content[last_match..m.start()]);
            new.push_str(&replacement(&caps)?);
            last_match = m.end();
        }
        tracing::trace!("Done matching");
        new.push_str(&text_content[last_match..]);
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_template_variables() {
        let template_content =
            "This is a {{cpu| default('2')}} and {{memory| default('4GB')}} test.";
        let template_vars = InstanceTemplate::find_vars(template_content);
        assert_eq!(template_vars.get("cpu"), Some(&Some("2".to_string())));
        assert_eq!(template_vars.get("memory"), Some(&Some("4GB".to_string())));
        assert!(!template_vars.contains_key("not_found"));
    }

    #[test]
    fn test_replace_template_variables() {
        let template_content =
            "This is a {{cpu| default('2')}} and {{memory| default('4GB')}} test.";
        let mut variable_values = HashMap::new();
        variable_values.insert("cpu".to_string(), "4".to_string());
        variable_values.insert("memory".to_string(), "8GB".to_string());
        let replaced = InstanceTemplate::replace_vars(template_content, &variable_values).unwrap();
        assert_eq!(replaced, "This is a 4 and 8GB test.");
    }

    #[test]
    fn test_replace_variables_with_defaults() {
        let template_content =
            "This is a {{cpu| default('2')}} and {{memory| default('4GB')}} test.";
        let variable_values = HashMap::new(); // No variables provided
        let replaced = InstanceTemplate::replace_vars(template_content, &variable_values).unwrap();
        assert_eq!(replaced, "This is a 2 and 4GB test.");
    }

    #[test]
    fn test_replace_variables_partial() {
        let template_content =
            "This is a {{cpu| default('2')}} and {{memory| default('4GB')}} test.";
        let mut variable_values = HashMap::new();
        variable_values.insert("cpu".to_string(), "4".to_string());
        // memory is not provided, should use default
        let replaced = InstanceTemplate::replace_vars(template_content, &variable_values).unwrap();
        assert_eq!(replaced, "This is a 4 and 4GB test.");
    }

    #[tokio::test]
    async fn test_async_template_initialization() {
        // This test verifies that our async template loading works correctly
        let result = Template::initialize_templates().await;

        // Should either succeed or fail gracefully (network might not be available in CI)
        match result {
            Ok(()) => {
                // Templates should be available now
                let templates = Template::get_templates();
                assert!(
                    templates.is_some(),
                    "Templates should be available after successful initialization"
                );

                if let Some(template_map) = templates {
                    println!("Successfully loaded {} templates", template_map.len());
                }
            }
            Err(e) => {
                // Network error is acceptable in test environment
                println!("Template loading failed (network might be unavailable): {e}");

                // Templates should still be None since initialization failed
                let templates = Template::get_templates();
                assert!(
                    templates.is_none(),
                    "Templates should be None when initialization fails"
                );
            }
        }
    }

    #[tokio::test]
    async fn test_multiple_initialization_calls() {
        // This test verifies that multiple calls to initialize don't cause issues
        // First initialization
        let result1 = Template::initialize_templates().await;

        // Second initialization should not panic and should warn about being already initialized
        let result2 = Template::initialize_templates().await;

        // Both should have the same result (either both succeed or both fail due to network)
        match (result1, result2) {
            (Ok(()), Ok(())) => {
                // Both succeeded - templates should be available
                assert!(Template::get_templates().is_some());
            }
            (Err(_), Err(_)) => {
                // Both failed due to network - templates should be None
                assert!(Template::get_templates().is_none());
            }
            _ => {
                panic!("Inconsistent initialization results");
            }
        }
    }
}
