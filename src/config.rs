use std::fs;

use crate::models::{Property, TemplateEntry};

pub fn load_properties() -> Vec<Property> {
    let path = "config.json";
    if let Ok(data) = fs::read_to_string(path) {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&data) {
            if let Some(props) = json.get("properties") {
                serde_json::from_value(props.clone()).unwrap_or_default()
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    }
}

pub fn save_properties(properties: &[Property]) {
    let path = "config.json";
    let mut obj = serde_json::Map::new();
    obj.insert(
        "properties".to_string(),
        serde_json::to_value(properties).unwrap_or_default(),
    );
    let json = serde_json::to_string_pretty(&serde_json::Value::Object(obj)).unwrap();
    let _ = fs::write(path, json);
}

pub fn load_templates() -> Vec<TemplateEntry> {
    let path = "templates.json";
    if let Ok(data) = fs::read_to_string(path) {
        if let Ok(entries) = serde_json::from_str::<Vec<TemplateEntry>>(&data) {
            return entries;
        }
    }
    vec![
        TemplateEntry {
            name: "ubuntu:22.04".to_string(),
            description: "Ubuntu 22.04 LTS".to_string(),
            containers: vec![],
            ports: vec![],
            download_url: "https://get.vestacp.com/templates/ubuntu-22.04.json".to_string(),
        },
        TemplateEntry {
            name: "alpine:3.18".to_string(),
            description: "Alpine 3.18".to_string(),
            containers: vec![],
            ports: vec![],
            download_url: "https://get.vestacp.com/templates/alpine-3.18.json".to_string(),
        },
        TemplateEntry {
            name: "debian:12".to_string(),
            description: "Debian 12".to_string(),
            containers: vec![],
            ports: vec![],
            download_url: "https://get.vestacp.com/templates/debian-12.json".to_string(),
        },
        TemplateEntry {
            name: "custom".to_string(),
            description: "Custom Template".to_string(),
            containers: vec![],
            ports: vec![],
            download_url: "".to_string(),
        },
    ]
}

// Update all properties with their corresponding container names
pub fn update_all_properties_container_names(_properties: &mut [Property]) {
    // No filtering: keep all containers from config.json
    // We'll handle missing containers in the UI rendering
}
