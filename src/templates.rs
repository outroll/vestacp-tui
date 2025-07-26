use std::fs;

use crate::models::Template;

// Helper function to get template description
pub fn get_template_description(template: &str) -> Option<String> {
    let path = "templates.json";
    let data = fs::read_to_string(path).ok()?;
    let templates: Vec<Template> = serde_json::from_str(&data).ok()?;
    templates
        .into_iter()
        .find(|entry| entry.name == template)
        .map(|entry| entry.description)
}
