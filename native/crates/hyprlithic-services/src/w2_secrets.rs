use serde_json::{Map, Value};
use std::collections::HashMap;
use zbus::blocking::{Connection, Proxy};
use zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value as ZValue};

use crate::util::ZeroizingString;

pub const SECRETS_BUS: &str = "org.freedesktop.secrets";
pub const SECRETS_PATH: &str = "/org/freedesktop/secrets";
pub const SECRETS_SERVICE_IFACE: &str = "org.freedesktop.Secret.Service";
pub const SECRETS_COLLECTION_IFACE: &str = "org.freedesktop.Secret.Collection";
pub const SECRETS_DEFAULT_ALIAS: &str = "/org/freedesktop/secrets/aliases/default";

/// Default attribute matching `KeyringStorage.qml`.
pub const HYPRLITHIC_APP_ATTR: &str = "application";
pub const HYPRLITHIC_APP_VALUE: &str = "hyprlithic";
pub const HYPRLITHIC_LABEL: &str = "Hyprlithic Safe Storage";

type SecretTuple<'a> = (ObjectPath<'a>, Vec<u8>, Vec<u8>, &'a str);
type OwnedSecretTuple = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

fn open_plain_session(conn: &Connection) -> Result<OwnedObjectPath, String> {
    let service = Proxy::new(conn, SECRETS_BUS, SECRETS_PATH, SECRETS_SERVICE_IFACE)
        .map_err(|e| format!("secrets proxy error: {e}"))?;
    let empty_input = ZValue::from("");
    let (_out, session_path): (OwnedValue, OwnedObjectPath) = service
        .call("OpenSession", &("plain", empty_input))
        .map_err(|e| format!("OpenSession failed: {e}"))?;
    Ok(session_path)
}

/// Looks up a secret matching `attributes` from `org.freedesktop.secrets`.
/// Returns `Ok(None)` if no matching item exists.
pub fn lookup_secret(attributes: &HashMap<String, String>) -> Result<Option<ZeroizingString>, String> {
    let conn = Connection::session().map_err(|e| format!("session bus error: {e}"))?;
    let service = Proxy::new(&conn, SECRETS_BUS, SECRETS_PATH, SECRETS_SERVICE_IFACE)
        .map_err(|e| format!("secrets proxy error: {e}"))?;

    let (unlocked, locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) = service
        .call("SearchItems", &(attributes.clone(),))
        .map_err(|e| format!("SearchItems failed: {e}"))?;

    let item_path = unlocked.first().or_else(|| locked.first());
    let Some(item_path) = item_path else {
        return Ok(None);
    };

    if unlocked.is_empty() {
        let (_unlocked_now, _prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) = service
            .call("Unlock", &(vec![item_path.as_ref()],))
            .map_err(|e| format!("Unlock failed: {e}"))?;
    }

    let session = open_plain_session(&conn)?;
    let secrets: HashMap<OwnedObjectPath, OwnedSecretTuple> = service
        .call("GetSecrets", &(vec![item_path.as_ref()], session.as_ref()))
        .map_err(|e| format!("GetSecrets failed: {e}"))?;

    let result = secrets.get(item_path).map(|(_, _, value_bytes, _)| {
        let mut bytes = value_bytes.clone();
        let s = String::from_utf8_lossy(&bytes).into_owned();
        crate::util::volatile_zero(&mut bytes);
        ZeroizingString::from(s)
    });

    if let Ok(sess_proxy) = Proxy::new(
        &conn,
        SECRETS_BUS,
        session.as_str(),
        "org.freedesktop.Secret.Session",
    ) {
        let _ = sess_proxy.call_noreply("Close", &());
    }

    Ok(result)
}

/// Stores a secret in the default collection of `org.freedesktop.secrets`, replacing any existing item
/// with matching `attributes`.
pub fn store_secret(
    label: &str,
    attributes: &HashMap<String, String>,
    secret: &ZeroizingString,
) -> Result<(), String> {
    let conn = Connection::session().map_err(|e| format!("session bus error: {e}"))?;
    let session = open_plain_session(&conn)?;
    let mut properties: HashMap<&str, ZValue<'_>> = HashMap::new();
    properties.insert("org.freedesktop.Secret.Item.Label", ZValue::from(label));
    let mut attrs_z: HashMap<&str, &str> = HashMap::new();
    for (k, v) in attributes {
        attrs_z.insert(k.as_str(), v.as_str());
    }
    properties.insert(
        "org.freedesktop.Secret.Item.Attributes",
        ZValue::from(attrs_z),
    );

    let secret_tuple: SecretTuple<'_> = (
        session.as_ref(),
        Vec::new(),
        secret.as_bytes().to_vec(),
        "text/plain",
    );

    let collection = Proxy::new(
        &conn,
        SECRETS_BUS,
        SECRETS_DEFAULT_ALIAS,
        SECRETS_COLLECTION_IFACE,
    )
    .map_err(|e| format!("default collection proxy error: {e}"))?;

    let (_item, _prompt): (OwnedObjectPath, OwnedObjectPath) = collection
        .call("CreateItem", &(properties, secret_tuple, true))
        .map_err(|e| format!("CreateItem failed: {e}"))?;

    if let Ok(sess_proxy) = Proxy::new(
        &conn,
        SECRETS_BUS,
        session.as_str(),
        "org.freedesktop.Secret.Session",
    ) {
        let _ = sess_proxy.call_noreply("Close", &());
    }
    Ok(())
}

/// Default attributes used by `KeyringStorage.qml`.
pub fn hyprlithic_keyring_attributes() -> HashMap<String, String> {
    let mut attrs = HashMap::new();
    attrs.insert(
        HYPRLITHIC_APP_ATTR.to_string(),
        HYPRLITHIC_APP_VALUE.to_string(),
    );
    attrs
}

/// Loads the nested JSON keyring document stored under `application=hyprlithic`.
pub fn load_keyring_json() -> Result<Value, String> {
    let attrs = hyprlithic_keyring_attributes();
    match lookup_secret(&attrs)? {
        Some(secret) => {
            let trimmed = secret.as_str().trim();
            if trimmed.is_empty() || !trimmed.starts_with('{') {
                return Ok(Value::Object(Map::new()));
            }
            serde_json::from_str(trimmed).map_err(|e| format!("invalid keyring JSON: {e}"))
        }
        None => Ok(Value::Object(Map::new())),
    }
}

/// Saves the nested JSON keyring document under `application=hyprlithic`.
pub fn save_keyring_json(data: &Value) -> Result<(), String> {
    let serialized = serde_json::to_string(data)
        .map_err(|e| format!("failed to serialize keyring JSON: {e}"))?;
    let secret = ZeroizingString::from(serialized);
    let attrs = hyprlithic_keyring_attributes();
    store_secret(HYPRLITHIC_LABEL, &attrs, &secret)
}

/// Sets a nested field inside a JSON object (matching `KeyringStorage.qml::setNestedField`).
pub fn set_nested_json_field(root: &mut Value, path: &[&str], value: Value) {
    if path.is_empty() {
        return;
    }
    if !root.is_object() {
        *root = Value::Object(Map::new());
    }
    let mut cur = root;
    for key in &path[..path.len() - 1] {
        let obj = cur.as_object_mut().expect("object guaranteed");
        if !obj.get(*key).is_some_and(Value::is_object) {
            obj.insert((*key).to_string(), Value::Object(Map::new()));
        }
        cur = obj.get_mut(*key).expect("just inserted");
    }
    let leaf = path[path.len() - 1];
    cur.as_object_mut()
        .expect("object guaranteed")
        .insert(leaf.to_string(), value);
}

/// Gets a nested field string value from a JSON keyring document.
pub fn get_nested_json_string(root: &Value, path: &[&str]) -> Option<ZeroizingString> {
    let mut cur = root;
    for key in path {
        cur = cur.get(*key)?;
    }
    cur.as_str().map(|s| ZeroizingString::from(s.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_json_set_and_get_redact_secret() {
        let mut root = Value::Object(Map::new());
        set_nested_json_field(
            &mut root,
            &["apiKeys", "wallhaven"],
            Value::String("wh_test_placeholder".into()),
        );
        let got = get_nested_json_string(&root, &["apiKeys", "wallhaven"]).unwrap();
        assert_eq!(got.as_str(), "wh_test_placeholder");
        assert_eq!(format!("{got:?}"), "ZeroizingString([REDACTED])");
    }

    #[test]
    fn default_attributes_match_qml() {
        let attrs = hyprlithic_keyring_attributes();
        assert_eq!(
            attrs.get("application").map(String::as_str),
            Some("hyprlithic")
        );
    }
}
