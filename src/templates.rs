use std::fs;

use crate::models::TemplateEntry;

// Helper function to get template description
pub fn get_template_description(template: &str) -> String {
    let path = "templates.json";
    if let Ok(data) = fs::read_to_string(path) {
        if let Ok(entries) = serde_json::from_str::<Vec<TemplateEntry>>(&data) {
            for entry in entries {
                if entry.name == template {
                    return entry.description;
                }
            }
        }
    }
    "No description available".to_string()
}
