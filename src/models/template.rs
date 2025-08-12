use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

use regex::Regex;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing::{debug, error, trace, warn};

use crate::models::PersistencyError;

/// A static collection of templates loaded from a remote source, or an empty
/// map if loading fails. This is declared as a static to have it available for
/// Serde deserialization of Template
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

#[derive(Debug, Clone, Serialize, Deserialize, Default, Eq)]
pub struct Template {
    pub name: String,
    pub description: String,
    pub containers: Vec<ContainerTemplate>,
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

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ContainerTemplate {
    pub name: String,
    pub url: String,
    pub image: String,
    #[serde(skip)]
    downloaded_template: Option<String>,
}

#[derive(Debug, Error)]
pub enum ContainerTemplateError {
    #[error(transparent)]
    Download(#[from] reqwest::Error),
    #[error(transparent)]
    Regex(#[from] regex::Error),
    #[error("Error occurred during variable replacement")]
    VariableReplacement(String),
}

impl ContainerTemplate {
    /// Downloads the template from the URL and returns the ready-to-use YAML configuration
    #[tracing::instrument(level = tracing::Level::DEBUG, ret, err)]
    pub fn get_ready_template(
        &mut self,
        vars: &HashMap<String, String>,
    ) -> Result<String, ContainerTemplateError> {
        let yaml = self.get_yaml()?;
        ContainerTemplate::replace_vars(yaml, vars)
            .map_err(ContainerTemplateError::VariableReplacement)
    }

    /// Retrieves the variables defined in the template file.
    ///
    /// Also saves the download for future use (hence the `&mut self`).
    pub fn get_vars(&mut self) -> Result<HashMap<String, Option<String>>, ContainerTemplateError> {
        Ok(Self::find_vars(self.get_yaml()?))
    }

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

    /// Finds variables in the template files
    /// Examples of form:
    /// ```txt
    /// {{cpu| default('2')}}
    /// ```
    /// The left part is the variable name, and the right part is the default value
    pub fn find_vars(file: &str) -> HashMap<String, Option<String>> {
        let re = Regex::new(r"\{\{\s*(.+?)\s*(?:\|\s*default\('([^']*)'\))?\s*\}\}").unwrap();
        re.captures_iter(file)
            .map(|cap| {
                let name = cap.get(1).map_or("", |m| m.as_str()).to_string();
                let default = cap.get(2).map(|m| m.as_str().to_string());
                (name, default)
            })
            .collect()
    }

    /// Replaces the variables in the file with the provided values.
    /// Examples of form:
    /// ```txt
    /// {{cpu| default('2')}}
    /// ```
    /// With input:
    /// cpu : "something"
    /// Should become
    /// ```
    /// 'something'
    /// ```
    fn replace_vars(file: &str, vars: &HashMap<String, String>) -> Result<String, String> {
        let replacer = |caps: &regex::Captures| -> Result<String, String> {
            let Some(binding) = caps.name("name") else {
                error!(?caps, "Variable name not matched.");
                return Err("Variable name not matched.".to_string());
            };

            let value = if let Some(value) = vars.get(binding.as_str()) {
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

        Self::replace_all(&re, file, replacer)
    }
    fn replace_all<E>(
        re: &Regex,
        haystack: &str,
        replacement: impl Fn(&regex::Captures) -> Result<String, E>,
    ) -> Result<String, E> {
        let mut new = String::with_capacity(haystack.len());
        let mut last_match = 0;
        for caps in re.captures_iter(haystack) {
            let m = caps.get(0).unwrap();
            new.push_str(&haystack[last_match..m.start()]);
            new.push_str(&replacement(&caps)?);
            last_match = m.end();
        }
        new.push_str(&haystack[last_match..]);
        Ok(new)
    }

    fn vars_regex() -> Result<Regex, regex::Error> {
        Regex::new(r"\{\{\s*(?<name>.+?)\s*\|\s*default\('(?<default>[^']*)'\)\s*\}\}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_vars() {
        let file = "This is a {{cpu| default('2')}} and {{memory| default('4GB')}} test.";
        let vars = ContainerTemplate::find_vars(file);
        assert_eq!(vars.get("cpu"), Some(&Some("2".to_string())));
        assert_eq!(vars.get("memory"), Some(&Some("4GB".to_string())));
        assert!(!vars.contains_key("not_found"));
    }

    #[test]
    fn test_replace_vars() {
        let file = "This is a {{cpu| default('2')}} and {{memory| default('4GB')}} test.";
        let mut vars = HashMap::new();
        vars.insert("cpu".to_string(), "4".to_string());
        vars.insert("memory".to_string(), "8GB".to_string());
        let replaced = ContainerTemplate::replace_vars(file, &vars).unwrap();
        assert_eq!(replaced, "This is a 4 and 8GB test.");
    }

    #[test]
    fn test_replace_vars_default() {
        let file = "This is a {{cpu| default('2')}} and {{memory| default('4GB')}} test.";
        let vars = HashMap::new(); // No variables provided
        let replaced = ContainerTemplate::replace_vars(file, &vars).unwrap();
        assert_eq!(replaced, "This is a 2 and 4GB test.");
    }

    #[test]
    fn test_replace_vars_mixed() {
        let file = "This is a {{cpu| default('2')}} and {{memory| default('4GB')}} test.";
        let mut vars = HashMap::new();
        vars.insert("cpu".to_string(), "4".to_string());
        // memory is not provided, should use default
        let replaced = ContainerTemplate::replace_vars(file, &vars).unwrap();
        assert_eq!(replaced, "This is a 4 and 4GB test.");
    }
}
