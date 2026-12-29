//! Pure rules: no IO, no clock, no environment. Days are `jiff::civil::Date`,
//! instants epoch milliseconds, durations seconds; who calls hands in today.

pub mod address;
pub mod agent;
pub mod changelog;
pub mod i18n;
pub mod leave;
pub mod masterdata;
pub mod notifications;
pub mod org;
pub mod paper;
pub mod permissions;
pub mod redirect;
pub mod user_colors;
pub mod worktime;
