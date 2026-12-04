pub mod chat;
pub mod embed;
pub mod generate;
pub mod models;
pub mod error;
pub mod agent;

#[cfg(test)]
mod chat_test;
#[cfg(test)]
mod embed_test;
#[cfg(test)]
mod generate_test;
#[cfg(test)]
mod models_test;
#[cfg(test)]
mod agent_test;
#[cfg(test)]
mod translate_test;