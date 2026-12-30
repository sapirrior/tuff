mod app;
mod audio;
mod game_loop;
mod options;
mod screens;

use app::TuffApp;
use tuff_auth::paths::{TuffPaths, tuff_data_dir};
use winit::event_loop::{ControlFlow, EventLoop};

fn main() {
    let data_dir = tuff_data_dir();
    let paths = TuffPaths::from_root(&data_dir).expect("Failed to initialize tuff data directory");

    let event_loop = EventLoop::new().expect("Failed to create winit event loop");
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = TuffApp::new(paths);
    event_loop.run_app(&mut app).expect("Event loop error");
}
