//! Small windows that say or ask one thing.

mod choose;
mod files;
mod message;
mod objects;
mod progress;
mod session_name;
mod user_guid;
mod values;

pub use choose::{Choice, Rows, choose};
pub use files::choose_file;
pub use message::{InfoMsg, InfoMsgOptions, YesNoOptions, YesNoResult, run_info_msg, yes_no};
pub use objects::{ask_object_percent, ask_object_replace};
pub(crate) use progress::run_with_status;
pub use progress::{ProgressKind, ProgressOptions, ProgressOverlay};
pub use session_name::ask_new_session;
pub use user_guid::ask_guid;
pub use values::{
    ask_model_size, ask_name_and_description, ask_value, ask_value_with_list, last_user_input,
};
