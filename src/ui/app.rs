use ratatui::DefaultTerminal;

use crate::config::{
    load_properties, load_templates, save_properties, update_all_properties_container_names,
};
use crate::container_ctrl::create_container_with_output;
use crate::models::{ContainerConfig, Property, Template};
use crate::ui::widgets::PropertyList;
use crate::ui::widgets::modal::Modal;

#[derive(Debug, Default)]
pub enum Focus {
    #[default]
    Properties,
    Containers,
    Modal(Box<Modal>),
}

#[derive(Debug, Default)]
pub struct App {
    /// Which part of the UI is currently focused.
    pub focus: Focus,
    /// List of templates available for creating containers.
    pub templates: Vec<Template>,
    /// List of properties (containers) managed by the app.
    pub properties: PropertyList,

    pub show_container_status_modal: bool, // Modal for container creation status
    pub container_status_output: String,   // Output of container creation
    pub container_list_focused: bool,      // True if containers list is focused
    pub selected_container: usize,         // Index of selected container when focused
    /// Modal for screen size too small warning
    /// This is managed separately from the Focus to avoid losing the state,
    /// as this modal can pop over any other modal at any time
    pub show_screen_too_small_modal: bool,
    /// Indicates whether the application should exit.
    /// This is set to true when the user wants to exit the application.
    pub exit: bool,
}

impl App {
    pub fn load() -> Self {
        let mut properties = load_properties();
        update_all_properties_container_names(&mut properties);
        Self {
            templates: load_templates(),
            properties: PropertyList::new(properties),
            ..Default::default()
        }
    }

    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        while !self.exit {
            terminal.draw(|frame| self.draw(frame))?;
            self.handle_events()?;
        }

        Ok(())
    }

    pub fn finish_create_property(&mut self, property: Property) {
        // Create container and capture output
        let cfg = ContainerConfig {
            name: property.name.clone(),
            image: property.template.clone(),
            project: None,
        };

        let (out, err) = create_container_with_output(&cfg, "incus");
        self.container_status_output = if err.trim().is_empty() {
            out
        } else {
            format!("{out}\n{err}")
        };
        self.show_container_status_modal = true;
        self.properties.push(property);
        // Save property to projects.json
        save_properties(&self.properties);
    }
}
