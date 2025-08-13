use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

use regex::Regex;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing::{debug, error, trace, warn};

use crate::models::PersistencyError;

/// A static collection of templates loaded from a remote source.
///
/// Templates are loaded once at startup and cached in memory. If loading fails,
/// an empty collection is used and a warning is logged.
///
/// This static is used for Serde deserialization of Template references in Property objects.
pub(crate) static TEMPLATES: LazyLock<HashMap<String, Arc<RwLock<Template>>>> =
    LazyLock::new(|| {
        let templates = Template::load_templates();

        if let Err(ref err) = templates {
            warn!(?err, "Failed to load templates, using empty collection.");
        }

        templates
            .unwrap_or_default()
            .into_iter()
            .map(|template| (template.name.clone(), Arc::new(RwLock::new(template))))
            .collect()
    });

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
    /// Loads templates from a remote JSON endpoint.
    ///
    /// By default, templates are loaded from the `VestaCP` templates index. This can be
    /// overridden by setting the `VESTA_TEMPLATES_URL` environment variable.
    ///
    /// # Errors
    ///
    /// Returns a `PersistencyError` if the HTTP request fails or the JSON cannot be parsed.
    #[tracing::instrument(level = tracing::Level::DEBUG, ret, err)]
    pub fn load_templates() -> Result<Vec<Self>, PersistencyError> {
        const DEFAULT_URL: &str = "https://get.vestacp.com/templates/index.json";
        const ENV_NAME: &str = "VESTA_TEMPLATES_URL";
        let env = std::env::var(ENV_NAME);
        let url = env.unwrap_or_else(|_| {
            warn!(%ENV_NAME, "Environment variable not set, using default URL.");
            DEFAULT_URL.to_string()
        });
        let templates: serde_json::Value = reqwest::blocking::get(url)?.json()?;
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
    downloaded_template: Option<String>,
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
    #[tracing::instrument(level = tracing::Level::DEBUG, ret, err)]
    pub fn get_ready_template(
        &mut self,
        template_vars: &HashMap<String, String>,
    ) -> Result<String, InstanceTemplateError> {
        let yaml = self.get_yaml()?;
        InstanceTemplate::replace_vars(yaml, template_vars)
            .map_err(InstanceTemplateError::VariableReplacement)
    }

    /// Retrieves the variables defined in the template file.
    ///
    /// Scans the template YAML for variable placeholders and extracts the variable
    /// names and their default values. Variables use the syntax `{{var_name| default('value')}}`.
    ///
    /// This method also caches the downloaded template for future use.
    pub fn get_vars(&mut self) -> Result<HashMap<String, Option<String>>, InstanceTemplateError> {
        Ok(Self::find_vars(self.get_yaml()?))
    }

    /// Downloads and caches the YAML template content.
    ///
    /// If the template has already been downloaded, returns the cached version.
    /// Otherwise, downloads it from the URL and caches it for future use.
    ///
    /// # Errors
    ///
    /// Returns a `reqwest::Error` if the HTTP request fails.
    fn get_yaml(&mut self) -> Result<&str, reqwest::Error> {
        if self.downloaded_template.is_none() {
            self.downloaded_template = Some({
                let this = &self;
                debug!("Downloading yaml config");
                // We could just get the bytes, as that is all that is needed to pass to standard input
                // But getting text makes this way more debuggable
                let yaml_config = reqwest::blocking::get(&this.url)?.text()?;
                trace!(%this.name, %yaml_config, "Downloaded config from template");
                Ok(yaml_config)
            }?);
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
        let re = Regex::new(r"\{\{\s*(.+?)\s*(?:\|\s*default\('([^']*)'\))?\s*\}\}").unwrap();
        re.captures_iter(template_content)
            .map(|cap| {
                let name = cap.get(1).map_or("", |m| m.as_str()).to_string();
                let default = cap.get(2).map(|m| m.as_str().to_string());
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

        let re = Self::vars_regex().map_err(|e| {
            error!(?e, "Failed to compile regex for variable matching.");
            e.to_string()
        })?;

        Self::replace_all(&re, template_content, replacer)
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
            new.push_str(&text_content[last_match..m.start()]);
            new.push_str(&replacement(&caps)?);
            last_match = m.end();
        }
        new.push_str(&text_content[last_match..]);
        Ok(new)
    }

    /// Creates a regex pattern for matching template variables.
    ///
    /// The pattern matches variables in the format:
    /// `{{variable_name| default('default_value')}}`
    ///
    /// Named capture groups:
    /// - `name`: The variable name
    /// - `default`: The default value (optional)
    fn vars_regex() -> Result<Regex, regex::Error> {
        Regex::new(r"\{\{\s*(?<name>.+?)\s*\|\s*default\('(?<default>[^']*)'\)\s*\}\}")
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
}
