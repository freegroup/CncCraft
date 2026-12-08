//! Format 0 → 1: the files written before the version field existed. Their layout is format 1
//! as it is; the step only gives the file its version field.

use super::Converter;
use serde_json::Value;

pub struct Converter0To1;

impl Converter for Converter0To1 {
    fn from(&self) -> u32 {
        0
    }
    fn to(&self) -> u32 {
        1
    }
    fn convert(&self, mut file: Value) -> Result<Value, String> {
        let Value::Object(map) = &mut file else {
            return Err("project file is not a JSON object".into());
        };
        map.insert(super::FIELD.into(), Value::from(1));
        Ok(file)
    }
}
