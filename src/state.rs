pub const VERSION: u64 = 1;

pub fn version_of(value: &serde_json::Value) -> Option<u64> {
    value_as_object(value)?;
    Some(
        value
            .get("version")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
    )
}

pub fn stamp(value: &mut serde_json::Value) {
    if let Some(fields) = value.as_object_mut() {
        fields.insert("version".to_string(), VERSION.into());
    }
}

fn value_as_object(value: &serde_json::Value) -> Option<()> {
    value.is_object().then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_version_reads_as_zero_and_stamp_writes_current() {
        let mut value = serde_json::json!({ "items": [] });
        assert_eq!(version_of(&value), Some(0));
        stamp(&mut value);
        assert_eq!(version_of(&value), Some(VERSION));
        assert_eq!(version_of(&serde_json::json!([])), None);
    }
}
