use std::path::PathBuf;

use clap::{ Parser };

use crate::{
    commands::{Command, serve},
    config::Config,
    error::Result,
};

#[derive(Parser)]
#[command(version, about)]
pub struct Args {
    /// Config directory
    #[arg(short, long, value_name = "DIR")]
    pub config_dir: Option<PathBuf>,

    /// Increases verbosity; may be specified up to three times
    #[arg(short, action = clap::ArgAction::Count)]
    pub verbosity: u8,

    #[command(subcommand)]
    pub command: Option<Command>,
}

impl Args {
    pub async fn run_command(self, config: &Config) -> Result<()> {
        match self.command {
            Some(Command::Serve(args)) => {
                // For serve command, run the server directly in foreground
                serve::run(config, &args).await
            }
            Some(command) => {
                let is_stop = matches!(command, Command::Stop(_));
                let (_server_handle, shutdown_tx) = crate::server::start_background_server(config, "/usr/share/rkllm-shell/hollama").await?;
                let tx = if is_stop {
                    Some(shutdown_tx)
                } else {
                    None
                };
                let result = command.run(config, tx).await;
                // For commands that don't stop the server (e.g., quit), forget
                // the JoinHandle so the server task continues running in the
                // background instead of being aborted when this function returns.
                if !is_stop {
                    std::mem::forget(_server_handle);
                }
                result
            }
            None => {
                let (_server_handle, shutdown_tx) = crate::server::start_background_server(config, "/usr/share/rkllm-shell/hollama").await?;
                let result = crate::commands::run_repl(config, shutdown_tx).await;
                // When exiting the REPL via quit, the server should keep running.
                // Forget the JoinHandle so the server task isn't aborted when
                // this function returns.
                std::mem::forget(_server_handle);
                result
            }
        }
    }
}
