//! OpenAPI contract generation and validation.

use std::fs;
use std::path::PathBuf;

use openapi_spec_validator_rs::{ErrorMode, Options, Outcome, validate};
use serde_json::Value;
use thiserror::Error;

/// Relative path of the committed OpenAPI contract.
pub const CONTRACT_PATH: &str = "api-docs/openapi/v3_0/apis_api_0.1.0.json";

/// Errors returned by contract generation and verification.
#[derive(Debug, Error)]
pub enum ContractError {
    /// JSON serialization or parsing failed.
    #[error("failed to serialize OpenAPI contract: {0}")]
    Json(#[from] serde_json::Error),
    /// The committed contract could not be read.
    #[error("failed to read committed OpenAPI contract: {0}")]
    Read(#[source] std::io::Error),
    /// The committed contract could not be written.
    #[error("failed to write committed OpenAPI contract: {0}")]
    Write(#[source] std::io::Error),
    /// The generated contract is invalid.
    #[error("generated OpenAPI contract is invalid: {0}")]
    Invalid(String),
    /// The committed contract differs from the generated contract.
    #[error("committed OpenAPI contract is stale; run `cargo run -p insight-api-docs -- generate`")]
    Drift,
}

/// Absolute path of the committed contract in this checkout.
pub fn contract_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .join(CONTRACT_PATH)
}

/// Generate the OpenAPI document from the control route table.
pub fn generate_value() -> Result<Value, ContractError> {
    let api = insight_control::http::router::openapi();
    let mut value = serde_json::to_value(api)?;
    convert_nullable_schemas_to_30(&mut value);
    if let Some(object) = value.as_object_mut() {
        object.insert("openapi".to_string(), Value::String("3.0.1".to_string()));
    }
    Ok(value)
}

/// Render the generated contract with a trailing newline.
pub fn render_contract() -> Result<String, ContractError> {
    let mut rendered = serde_json::to_string_pretty(&generate_value()?)?;
    rendered.push('\n');
    Ok(rendered)
}

/// Validate a generated OpenAPI document.
pub fn validate_contract(value: &Value) -> Result<(), ContractError> {
    let options = Options {
        errors: ErrorMode::All,
        ..Options::default()
    };
    match validate(value, &options) {
        Outcome::Valid => Ok(()),
        Outcome::Invalid(errors) => Err(ContractError::Invalid(
            errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )),
        Outcome::Error(message) => Err(ContractError::Invalid(message)),
    }
}

/// Write the generated contract to its committed path.
pub fn write_contract() -> Result<(), ContractError> {
    let path = contract_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(ContractError::Write)?;
    }
    fs::write(path, render_contract()?).map_err(ContractError::Write)
}

/// Validate the committed contract and fail when it differs from the generated contract.
pub fn verify_contract() -> Result<(), ContractError> {
    let value = generate_value()?;
    validate_contract(&value)?;
    let committed = fs::read_to_string(contract_path()).map_err(ContractError::Read)?;
    let rendered = serde_json::to_string_pretty(&value)? + "\n";
    if committed != rendered {
        return Err(ContractError::Drift);
    }
    Ok(())
}

fn convert_nullable_schemas_to_30(value: &mut Value) {
    match value {
        Value::Object(object) => {
            let nullable_type = object.get("type").and_then(Value::as_array).map(|types| {
                types
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            });
            if let Some(types) = nullable_type
                && types.iter().any(|kind| kind == "null")
            {
                let non_null = types
                    .into_iter()
                    .filter(|kind| kind != "null")
                    .collect::<Vec<_>>();
                if non_null.len() == 1 {
                    object.insert("type".to_string(), Value::String(non_null[0].clone()));
                    object.insert("nullable".to_string(), Value::Bool(true));
                }
            }
            convert_nullable_ref_one_of(object);
            object.remove("propertyNames");
            for child in object.values_mut() {
                convert_nullable_schemas_to_30(child);
            }
        }
        Value::Array(items) => {
            for item in items {
                convert_nullable_schemas_to_30(item);
            }
        }
        _ => {}
    }
}

fn convert_nullable_ref_one_of(object: &mut serde_json::Map<String, Value>) {
    let Some(Value::Array(items)) = object.get("oneOf") else {
        return;
    };
    if items.len() != 2 {
        return;
    }
    let mut reference = None;
    let mut has_null = false;
    for item in items {
        let Some(item_object) = item.as_object() else {
            return;
        };
        if item_object.get("type").and_then(Value::as_str) == Some("null") && item_object.len() == 1
        {
            has_null = true;
        } else if item_object.get("$ref").is_some() {
            reference = Some(item_object.clone());
        } else {
            return;
        }
    }
    let (Some(mut reference), true) = (reference, has_null) else {
        return;
    };
    let Some(reference_uri) = reference.remove("$ref") else {
        return;
    };
    let description = reference.remove("description");
    object.remove("oneOf");
    object.insert("nullable".to_string(), Value::Bool(true));
    object.insert(
        "allOf".to_string(),
        Value::Array(vec![Value::Object(
            [("$ref".to_string(), reference_uri)].into_iter().collect(),
        )]),
    );
    for (key, value) in reference {
        object.entry(key).or_insert(value);
    }
    if let Some(description) = description {
        object
            .entry("description".to_string())
            .or_insert(description);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_contract_is_valid_openapi_3_0_1() {
        let value = generate_value().expect("contract serializes");
        assert_eq!(value["openapi"], "3.0.1");
        validate_contract(&value).expect("contract is valid");
    }

    #[test]
    fn committed_contract_matches_generated_contract() {
        verify_contract().expect("committed contract is up to date and valid");
    }
}
