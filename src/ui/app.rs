use ratatui::DefaultTerminal;
use ratatui::crossterm::event::KeyCode;
use ratatui::widgets::ListState;

use crate::config::{
    load_properties, load_templates, save_properties, update_all_properties_container_names,
};
use crate::container_ctrl::create_container_with_output;
use crate::models::{ContainerConfig, Property, TemplateEntry};
use crate::ui::app::modal::CreateProperty;
use crate::ui::handle_events;

pub mod modal;
use modal::Modal;

#[derive(Debug, Default)]
pub enum Focus {
    #[default]
    Properties,
    Containers,
    Modal(Modal),
}

#[derive(Debug, Default)]
pub struct App {
    pub focus: Focus,
    pub show_delete_modal: bool,
    pub delete_input: String,
    pub templates: Vec<TemplateEntry>,
    pub properties: Vec<Property>,
    pub property_list_state: ListState,
    pub property_create_state: ListState,

    pub show_deployment_key_modal: bool,    // New modal state
    pub deployment_key_value: String,       // Holds the generated key for modal
    pub show_edit_modal: bool,              // Edit modal state
    pub edit_name_input: String,            // Input for editing name
    pub show_container_status_modal: bool,  // Modal for container creation status
    pub container_status_output: String,    // Output of container creation
    pub container_list_focused: bool,       // True if containers list is focused
    pub selected_container: usize,          // Index of selected container when focused
    pub show_bash_modal: bool,              // Modal for bash prompt
    pub bash_output: String,                // Output of incus exec
    pub show_screen_too_small_modal: bool,  // New state for screen size modal
    pub shown_screen_too_small_modal: bool, // Track if modal was already shown
    pub exit: bool,                         // Flag to exit the app
}

impl App {
    pub fn load() -> Self {
        let mut properties = load_properties();
        update_all_properties_container_names(&mut properties);
        Self {
            templates: load_templates(),
            property_list_state: ListState::default(),
            properties,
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

    fn handle_events(&mut self) -> std::io::Result<()> {
        use ratatui::crossterm::event::{self, Event};

        if let Event::Key(key) = event::read()? {
            handle_events(self, key);
        }

        // Handle screen too small modal separately
        if self.show_screen_too_small_modal {
            if let Event::Key(key) = event::read()? {
                match key.code {
                    KeyCode::Enter | KeyCode::Esc => {
                        self.show_screen_too_small_modal = false;
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    pub fn finish_create_property(&mut self) {
        // move out of focus, avoid cloning
        let focus = std::mem::take(&mut self.focus);
        if let Focus::Modal(Modal::CreateProperty(CreateProperty { property, .. })) = focus {
            // Save property to projects.json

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
            save_properties(&self.properties);
        }
    }
}
