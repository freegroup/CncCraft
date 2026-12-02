//! The ids of the things in a document: shapes, groups, construction lines. Each is a GUID, made
//! where the thing is made: no count is kept, and no two things anywhere get the same id.

use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct Guid(uuid::Uuid);

impl Guid {
    /// A new id, there for the first time.
    pub fn new() -> Guid {
        Guid(uuid::Uuid::new_v4())
    }
}

impl Default for Guid {
    fn default() -> Guid {
        Guid::new()
    }
}

/// The id older files gave as a number: the same number is always the same id, so what refers to it
/// (a toolpath, a relation, a group) still does.
impl From<u64> for Guid {
    fn from(n: u64) -> Guid {
        Guid(uuid::Uuid::from_u128(n as u128))
    }
}

impl std::str::FromStr for Guid {
    type Err = uuid::Error;
    fn from_str(s: &str) -> Result<Guid, uuid::Error> {
        s.parse().map(Guid)
    }
}

impl std::fmt::Display for Guid {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::fmt::Debug for Guid {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl<'de> Deserialize<'de> for Guid {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Guid, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Kept {
            Guid(uuid::Uuid),
            Number(u64),
        }
        Ok(match Kept::deserialize(d)? {
            Kept::Guid(id) => Guid(id),
            Kept::Number(n) => Guid::from(n),
        })
    }
}

impl Guid {
    /// An id fixed in the program (the material plate's).
    pub const fn fixed(n: u128) -> Guid {
        Guid(uuid::Uuid::from_u128(n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_id_is_new_and_one_from_an_older_file_stays_the_same() {
        assert_ne!(Guid::new(), Guid::new());
        let id = Guid::new();
        assert_eq!(serde_json::from_str::<Guid>(&serde_json::to_string(&id).unwrap()).unwrap(), id);
        let (a, b): (Guid, Guid) = (serde_json::from_str("7").unwrap(), serde_json::from_str("7").unwrap());
        assert_eq!((a, b), (Guid::from(7), Guid::from(7)));
        assert_ne!(a, Guid::from(8));
        assert_eq!(id.to_string().parse::<Guid>().unwrap(), id);
    }
}
