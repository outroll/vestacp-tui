use ratatui::DefaultTerminal;
use ratatui::widgets::ListState;

use crate::config::{load_properties, load_templates, update_all_properties_container_names};
use crate::models::Property;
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
    pub show_create_modal: bool,
    pub show_delete_modal: bool,
    pub delete_input: String,
    pub container_name: String,
    pub domain_name: String,
    pub template_idx: usize,
    pub templates: Vec<String>,
    pub custom_params: String,
    pub focus_field: usize, // 0: name, 1: domain, 2: template, 3: params, 4: create btn
    pub properties: Vec<Property>,
    pub property_list_state: ListState,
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
        use crossterm::event::{self, Event};

        if let Event::Key(key) = event::read()? {
            handle_events(self, key);
        }

        // Handle screen too small modal separately
        if self.show_screen_too_small_modal {
            if let Event::Key(key) = event::read()? {
                use crossterm::event::KeyCode;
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

    pub fn reset_create_modal_fields(&mut self) {
        self.container_name.clear();
        self.domain_name.clear();
        self.template_idx = 0;
        self.custom_params.clear();
        self.focus_field = 0;
    }

    pub fn is_any_modal_open(&self) -> bool {
        self.show_create_modal
            || self.show_delete_modal
            || self.show_deployment_key_modal
            || self.show_edit_modal
            || self.show_container_status_modal
            || self.show_bash_modal
            || self.show_screen_too_small_modal
    }

    pub fn close_all_modals(&mut self) {
        self.show_create_modal = false;
        self.show_delete_modal = false;
        self.show_deployment_key_modal = false;
        self.show_edit_modal = false;
        self.show_container_status_modal = false;
        self.show_bash_modal = false;
        self.show_screen_too_small_modal = false;
    }
}
