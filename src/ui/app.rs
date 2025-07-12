use crate::config::{load_properties, load_templates, update_all_properties_container_names};
use crate::models::Property;

pub struct AppState {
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
    pub selected_property: usize,           // index of selected property
    pub show_deployment_key_modal: bool,    // New modal state
    pub deployment_key_value: String,       // Holds the generated key for modal
    pub show_help_modal: bool,              // Help modal state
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
}

impl Default for AppState {
    fn default() -> Self {
        let mut properties = load_properties();
        update_all_properties_container_names(&mut properties);
        Self {
            show_create_modal: false,
            show_delete_modal: false,
            delete_input: String::new(),
            container_name: String::new(),
            domain_name: String::new(),
            template_idx: 0,
            templates: load_templates(),
            custom_params: String::new(),
            focus_field: 0,
            properties,
            selected_property: 0,
            show_deployment_key_modal: false,
            deployment_key_value: String::new(),
            show_help_modal: false,
            show_edit_modal: false,
            edit_name_input: String::new(),
            show_container_status_modal: false,
            container_status_output: String::new(),
            container_list_focused: false,
            selected_container: 0,
            show_bash_modal: false,
            bash_output: String::new(),
            show_screen_too_small_modal: false,
            shown_screen_too_small_modal: false,
        }
    }
}

impl AppState {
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
            || self.show_help_modal
            || self.show_edit_modal
            || self.show_container_status_modal
            || self.show_bash_modal
            || self.show_screen_too_small_modal
    }

    pub fn close_all_modals(&mut self) {
        self.show_create_modal = false;
        self.show_delete_modal = false;
        self.show_deployment_key_modal = false;
        self.show_help_modal = false;
        self.show_edit_modal = false;
        self.show_container_status_modal = false;
        self.show_bash_modal = false;
        self.show_screen_too_small_modal = false;
    }
}
