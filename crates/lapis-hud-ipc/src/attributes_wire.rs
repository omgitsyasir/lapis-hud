//! The IPC 1.3 run-attribute shapes, written by hand until `lapis-ipc-types` has them
//! (P8-hud-01 phase B swaps these bodies for its types and adds core's fixtures
//! `set-run-attribute`, `set-run-attribute-invalid` and `notify-run-attributes-changed`;
//! every hello fixture's result gains `protocolMinor: 3`). Nothing else in the crate knows
//! these names or shapes: the rest goes through the functions here.

use std::collections::BTreeMap;

use lapis_ipc_types::{Invalid, Request};
use serde_json::{json, Value};

use crate::attributes::RunAttributes;

/// The request that sets or removes one run attribute.
pub(crate) const SET_RUN_ATTRIBUTE: &str = "setRunAttribute";
/// The notification with every attribute of the run, after any change.
pub(crate) const RUN_ATTRIBUTES_CHANGED: &str = "runAttributesChanged";
/// `data.code` of a `setRunAttribute` refused for its key or value.
pub(crate) const INVALID_ATTRIBUTE: &str = "run.invalidAttribute";
/// The longest value, in bytes.
pub(crate) const MAX_ATTRIBUTE_VALUE: usize = 256;
/// The most attributes a run has.
pub(crate) const MAX_ATTRIBUTES: usize = 32;
/// `setRunAttribute`s a connection may send a second, on top of the run's request budget;
/// going over either is `ipc.rateLimited`.
pub(crate) const MAX_SETS_PER_SECOND: u32 = 10;
/// The longest key, in bytes.
const MAX_KEY: usize = 64;

/// `^[a-z][A-Za-z0-9.]{0,63}$`.
pub(crate) fn valid_key(key: &str) -> bool {
    let bytes = key.as_bytes();
    let Some((first, rest)) = bytes.split_first() else {
        return false;
    };
    bytes.len() <= MAX_KEY
        && first.is_ascii_lowercase()
        && rest
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'.')
}

/// `protocolMinor` of a `hello` result; `None` when absent or not a `u32`.
pub(crate) fn protocol_minor(hello_result: &Value) -> Option<u32> {
    let minor = hello_result.get("protocolMinor")?.as_u64()?;
    u32::try_from(minor).ok()
}

/// `setRunAttribute` as a JSON-RPC request. `value` is always written: `null` removes the
/// attribute. A key or value out of bounds is refused before anything is sent.
pub(crate) fn encode_set(id: Value, key: &str, value: Option<&str>) -> Result<Value, Invalid> {
    if !valid_key(key) {
        return Err(Invalid::new("key", "is not a valid attribute key"));
    }
    if value.is_some_and(|value| value.len() > MAX_ATTRIBUTE_VALUE) {
        return Err(Invalid::new("value", "is longer than 256 bytes"));
    }
    let params = json!({"key": key, "value": value});
    let request = Request::new(Some(id), SET_RUN_ATTRIBUTE, Some(params));
    // A request of strings and JSON values always serialises.
    Ok(serde_json::to_value(request).unwrap_or_default())
}

/// The `attributes` member of `object` (a `sessionInfo` or `setRunAttribute` result, or a
/// `runAttributesChanged` notice): an object of strings, at most [`MAX_ATTRIBUTES`] of them.
/// Anything else, or no such member, is `None`.
pub(crate) fn attributes_of(object: &Value) -> Option<RunAttributes> {
    let members = object.get("attributes")?.as_object()?;
    if members.len() > MAX_ATTRIBUTES {
        return None;
    }
    let mut map = BTreeMap::new();
    for (key, value) in members {
        map.insert(key.clone(), value.as_str()?.to_owned());
    }
    Some(RunAttributes::from_map(map))
}

/// The attributes a `runAttributesChanged` notice carries.
pub(crate) fn notice(params: Value) -> Option<RunAttributes> {
    attributes_of(&params)
}

#[cfg(test)]
#[path = "attributes_wire_tests.rs"]
mod tests;
