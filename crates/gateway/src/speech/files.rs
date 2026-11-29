//! Getting the speech files (S-23.4). For now: the speech runtime's builds
//! ([`builds`]) and which one this computer gets ([`choice`]). Fetching and
//! unpacking them comes with the speech load (milestone 20.6).

pub(crate) mod builds;
pub(crate) mod choice;
