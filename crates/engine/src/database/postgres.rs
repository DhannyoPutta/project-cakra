use super::{Database, Login, Text};
use crate::run::Failure;

pub(super) fn read(_sql: &str) -> Result<Text, Failure> {
    Err(Failure::new("not built yet"))
}

pub(super) fn open(_login: &Login) -> Result<Box<dyn Database>, Failure> {
    Err(Failure::new("not built yet"))
}
