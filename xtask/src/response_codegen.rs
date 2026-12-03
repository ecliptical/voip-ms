//! Walks merged response `Shape` trees and emits typed `*Response`
//! structs into `src/generated.rs`.
//!
//! Naming:
//! * Top-level type for method `getBalance` → `GetBalanceResponse`.
//! * Nested object types are named by path: the `balance` sub-object of
//!   `getBalance` becomes `GetBalanceResponseBalance`.
//! * List elements drop a trailing plural `s`/`es` where it doesn't
//!   collide: the elements of `dids: [...]` in `getDIDsInfo` become
//!   `GetDIDsInfoResponseDID`.
//!
//! Scalar and object fields are `Option<T>` so unexpected omissions don't fail
//! deserialization; list fields are a bare `Vec<T>` defaulting to empty, since
//! VoIP.ms signals an empty collection by omitting the field. Scalar types map
//! to:
//!
//! | Inferred type | Rust type        | Deserializer                                       |
//! |---------------|------------------|----------------------------------------------------|
//! | `string`      | `String`         | (default)                                          |
//! | `integer`     | `u64`            | `deserialize_opt_u64_from_string_or_number`        |
//! | `decimal`     | `rust_decimal::Decimal` | `deserialize_opt_decimal_from_string_or_number` |
//! | `bool_yn` / `bool_01` | `bool`   | `deserialize_opt_bool_from_string_number_or_yn`    |
//! | `date`        | `voip_ms::Reported<jiff::civil::Date>`     | `deserialize_opt_reported_date`   |
//! | `datetime`    | `Reported<jiff::civil::DateTime>` | `deserialize_opt_reported_datetime` |

use std::collections::BTreeMap;

use crate::extract::{ScalarTy, Shape};
use crate::field_overrides::Resolver;
use crate::{acronyms_sorted, camel_to_pascal};

/// Render all `*Response` structs for the methods in `responses`.
///
/// `method_names` enumerates methods in the canonical (WSDL) order so
/// the output is stable across runs. `test_methods` names the methods that
/// take a `test` flag, whose `status` can be `success_test`.
pub fn emit_response_structs(
    method_names: &[String],
    test_methods: &std::collections::BTreeSet<&str>,
    responses: &BTreeMap<String, Shape>,
    resolver: &Resolver,
    enums_used: &mut std::collections::BTreeSet<String>,
) -> Result<String, String> {
    let acronyms = acronyms_sorted();
    let mut out = String::new();
    for op in method_names {
        let Some(shape) = responses.get(op) else {
            continue;
        };

        let pascal = camel_to_pascal(op, &acronyms);
        let root = format!("{pascal}Response");
        let mut emitter = Emitter::new(
            resolver,
            root.clone(),
            test_methods.contains(op.as_str()),
            enums_used,
        );
        emitter.emit_struct(&root, shape);

        out.push_str(&format!(
            "\n/// Response body for [`Client::{}`] (wire method `{op}`).\n",
            crate::camel_to_snake(op, &acronyms),
        ));

        if !emitter.unsupported.is_empty() {
            return Err(format!("{op}: {}", emitter.unsupported.join("; ")));
        }

        out.push_str(&emitter.into_text());
    }

    Ok(out)
}

/// Where one response timestamp lands in the emitted structs, and the path
/// that reaches its JSON value.
#[derive(Debug)]
pub struct TimestampField {
    /// `"StructName.field"`, the key a per-struct type override is registered
    /// under.
    pub struct_path: String,
    /// The `/`-separated path `crate::attach_offset` takes, with `*` for every
    /// element of a list.
    pub json_path: String,
}

/// Every `datetime` scalar in `op`'s response shape, named the way
/// [`emit_response_structs`] emits it.
///
/// A `datetime` the walk cannot name is an error rather than a silent omission:
/// the field would still be emitted, as a bare `jiff::civil::DateTime`, and the offset
/// the request carried would be dropped for it alone -- the miss the
/// `fields.is_empty()` check in `cmd_gen` cannot see, because some other field
/// covered it.
pub fn timestamp_fields(op: &str, shape: &Shape) -> Result<Vec<TimestampField>, String> {
    let acronyms = acronyms_sorted();
    let root = format!("{}Response", camel_to_pascal(op, &acronyms));
    // `emit_struct` promotes a response that is not a record into a one-field
    // one, so the value lands under that field's name and is reached through it.
    // Synthesizing the same field here keeps the walk and the emitter naming one
    // thing, rather than two rules that can drift apart.
    let promoted;
    let shape = match shape {
        Shape::Object(_) => shape,
        Shape::Scalar { .. } => {
            promoted = Shape::Object(vec![("value".to_string(), shape.clone())]);
            &promoted
        }

        Shape::List(_) => {
            promoted = Shape::Object(vec![("items".to_string(), shape.clone())]);
            &promoted
        }

        Shape::Map(_) => {
            promoted = Shape::Object(vec![("entries".to_string(), shape.clone())]);
            &promoted
        }
    };

    let mut found = Vec::new();
    collect_timestamps(&root, "", shape, &mut found)?;
    Ok(found)
}

/// Whether `shape` holds a `datetime` anywhere inside it.
///
/// The unaddressable-shape guards ask this before refusing: a shape this walk
/// cannot name is only a problem when there is something in it to name, and
/// failing the whole run over a nested list of strings would stop a codegen that
/// has nothing to get wrong.
fn holds_timestamp(shape: &Shape) -> bool {
    match shape {
        Shape::Scalar {
            ty: ScalarTy::DateTime,
            ..
        } => true,
        Shape::Scalar { .. } => false,
        Shape::Object(fields) => fields.iter().any(|(_, sub)| holds_timestamp(sub)),
        Shape::List(inner) | Shape::Map(inner) => holds_timestamp(inner),
    }
}

fn collect_timestamps(
    struct_name: &str,
    json_prefix: &str,
    shape: &Shape,
    out: &mut Vec<TimestampField>,
) -> Result<(), String> {
    let fields = match shape {
        Shape::Object(fields) => fields,
        // Reached only through a collection's element shape, since the root is a
        // record by the time `timestamp_fields` is done with it. A bare
        // timestamp here is an element of a list or a value of a map, and a path
        // ends at a field name, so there is nothing to name it with.
        Shape::Scalar {
            ty: ScalarTy::DateTime,
            ..
        } => {
            return Err(format!(
                "{struct_name} holds a bare timestamp at `{json_prefix}` rather than one \
                 under a field, which `attach_offset` has no path form for"
            ));
        }

        // A collection directly inside another. `attach_offset` would in fact
        // reach `/x/*/*/date`, but the emitter wraps a nested list in a record
        // of its own, so the path and the struct it lands on stop agreeing.
        // Supporting it is a decision about both, not a default.
        Shape::List(_) | Shape::Map(_) if holds_timestamp(shape) => {
            return Err(format!(
                "{struct_name} at `{json_prefix}` nests a collection holding a timestamp \
                 directly inside another, which this walk does not name"
            ));
        }

        _ => return Ok(()),
    };

    // Mirrors `emit_record`'s dedupe, so a key the `print_r` source repeats
    // yields the one field the struct actually has.
    let mut seen = std::collections::HashSet::new();
    for (fname, sub) in fields {
        if !seen.insert(fname.as_str()) {
            continue;
        }

        let json_path = format!("{json_prefix}/{fname}");
        match sub {
            Shape::Scalar {
                ty: ScalarTy::DateTime,
                ..
            } => out.push(TimestampField {
                struct_path: format!("{struct_name}.{fname}"),
                json_path,
            }),
            Shape::Object(_) => {
                collect_timestamps(&nested_type_name(struct_name, fname), &json_path, sub, out)?;
            }

            Shape::List(inner) => collect_timestamps(
                &element_type_name(struct_name, fname),
                &format!("{json_path}/*"),
                inner,
                out,
            )?,
            // `attach_offset`'s `*` means "every element of a list", and over an
            // object it means the bare single record VoIP.ms sends in place of a
            // one-element list -- so it cannot also mean "every value of a map".
            // No offset op returns a map today; one that did would need the path
            // syntax extended first, which is a decision, not a default.
            Shape::Map(inner) if holds_timestamp(inner) => {
                return Err(format!(
                    "{struct_name}.{fname} is a map whose values carry a timestamp; \
                     `attach_offset` has no path form that reaches it"
                ));
            }

            Shape::Map(_) => {}

            Shape::Scalar { .. } => {}
        }
    }

    Ok(())
}

/// The derives every generated `*Response` struct carries.
///
/// `PartialEq`/`Eq` let a whole response be compared, deduped, or diffed
/// without writing it out field by field. No `Default`: a response is
/// received, never built, and a defaulted one would claim
/// `voip_ms::ApiStatus::Success` over empty fields. The per-field
/// `#[serde(default)]` is unaffected -- it defaults the field's own type.
const RESPONSE_DERIVES: &str = "#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]\n";

struct Emitter<'a> {
    /// Structs emitted in dependency-friendly order (children appended
    /// before any later sibling that references them).
    structs: Vec<String>,
    resolver: &'a Resolver<'a>,
    /// Every substituted type a response field lands on, so the generator can
    /// emit each declared enum's reader only where one is read.
    enums_used: &'a mut std::collections::BTreeSet<String>,
    /// The method's top-level response struct. Its `status` is the envelope's
    /// own, typed `voip_ms::ApiStatus`; a nested struct's same-named field
    /// (a fax's, a port's) is unrelated and keeps its inferred type.
    root: String,
    /// Whether the method takes a `test` flag, so its `status` can be
    /// `voip_ms::ApiStatus::SuccessTest`.
    takes_test: bool,
    /// Shapes this emitter would have to guess at, collected rather than
    /// emitted. See [`Emitter::element_scalar_type`].
    unsupported: Vec<String>,
}

impl<'a> Emitter<'a> {
    fn new(
        resolver: &'a Resolver<'a>,
        root: String,
        takes_test: bool,
        enums_used: &'a mut std::collections::BTreeSet<String>,
    ) -> Self {
        Self {
            structs: Vec::new(),
            resolver,
            enums_used,
            root,
            takes_test,
            unsupported: Vec::new(),
        }
    }

    fn into_text(self) -> String {
        self.structs.join("\n")
    }

    /// Emit a struct named `name` whose body comes from `shape`.
    /// `shape` should be either an Object (record) or a List (top-level
    /// list — wraps as `{ items: Vec<…> }`); a scalar at the root is
    /// promoted into a single-field record `{ value: T }`.
    fn emit_struct(&mut self, name: &str, shape: &Shape) {
        match shape {
            Shape::Object(fields) => self.emit_record(name, fields),
            Shape::List(_) => {
                // The whole list goes to `field_type`, not its element, so the
                // element struct is named by `element_type_name` -- the one rule
                // `timestamp_fields` also follows. Naming it from the element
                // here instead took the `Object` branch and produced `Items`
                // against the walk's `Item`, so an override registered on the
                // walk's name reached nothing. The `Map` arm below passes the
                // whole shape for the same reason.
                let items_ty = self.field_type(name, "items", shape);
                let body = format!(
                    "{RESPONSE_DERIVES}pub struct {name} {{\n    \
                         #[serde(default, deserialize_with = \"crate::responses::deserialize_vec_from_single_or_seq\")]\n    \
                         pub items: {items_ty},\n\
                     }}\n",
                );

                self.structs.push(body);
            }

            Shape::Scalar { .. } => {
                // Through the same override lookup `emit_record` uses: the
                // promoted `value` is a field like any other, and a type
                // registered against it (a record-listing timestamp, say) has to
                // reach it or the generated field silently keeps the raw type.
                let override_ = self.resolver.resolve(name, "value", true);
                let inner_ty = match override_ {
                    Some(o) => o.response_type().to_string(),
                    None => self.scalar_rust_type(shape),
                };
                self.enums_used.insert(inner_ty.clone());
                let deser = match override_ {
                    Some(o) => o.response_deserializer.as_deref(),
                    None => scalar_deserializer(shape),
                };
                let doc = render_field_doc(override_.and_then(|o| o.response_doc.as_deref()));
                let attrs = render_field_attrs(deser);
                let body = format!(
                    "{RESPONSE_DERIVES}pub struct {name} {{\n\
                         {doc}{attrs}    pub value: Option<{inner_ty}>,\n\
                     }}\n",
                );

                self.structs.push(body);
            }

            Shape::Map(_) => {
                let map_ty = self.field_type(name, "entries", shape);
                let body = format!(
                    "{RESPONSE_DERIVES}pub struct {name} {{\n    \
                         #[serde(default, deserialize_with = \"crate::responses::deserialize_map\")]\n    \
                         pub entries: {map_ty},\n\
                     }}\n",
                );

                self.structs.push(body);
            }
        }
    }

    fn emit_record(&mut self, name: &str, fields: &[(String, Shape)]) {
        // The PHP `print_r` source occasionally emits the same key twice
        // at the same nesting level (typically a `[status]` shown for
        // both a generic and a specific success state). Dedupe by name,
        // keeping the first occurrence — the second is virtually always
        // a duplicate sample of the same field.
        let mut seen = std::collections::HashSet::new();
        let mut deduped: Vec<&(String, Shape)> = Vec::with_capacity(fields.len());
        for entry in fields {
            if seen.insert(entry.0.as_str()) {
                deduped.push(entry);
            }
        }

        let acronyms = acronyms_sorted();
        let mut body = String::new();
        body.push_str(RESPONSE_DERIVES);
        body.push_str(&format!("pub struct {name} {{\n"));
        for (fname, sub) in deduped {
            // The envelope's own status, which `Client::fetch` has already
            // classified by the time a typed call returns. Typed rather than
            // left a raw string so a caller reads which case it is -- `success`
            // or an empty-collection code -- instead of parsing it again. It is
            // not optional: `check_status` has already required the field.
            if name == self.root && fname == "status" {
                body.push_str(
                    "    /// The status VoIP.ms reported for the call: [`ApiStatus::Success`],\n",
                );
                if self.takes_test {
                    body.push_str(
                        "    /// [`ApiStatus::SuccessTest`] for a call made with `test` set,\n",
                    );
                }

                body.push_str(
                    "    /// or the empty-collection code\n    \
                     /// ([`ApiStatus::is_empty_collection`]) for a list with no entries.\n",
                );
                body.push_str("    pub status: ApiStatus,\n");
                continue;
            }

            let rust_ident = crate::field_ident(name, fname, &acronyms);
            // The name-based table only applies to scalar-shaped fields: a
            // substituted scalar type can never stand in for a list/object.
            let override_ = self
                .resolver
                .resolve(name, fname, matches!(sub, Shape::Scalar { .. }));
            let rust_ty = match override_ {
                Some(o) => o.response_type().to_string(),
                None => self.field_type(name, fname, sub),
            };
            self.enums_used.insert(rust_ty.clone());
            let deser = match override_ {
                Some(o) => o.response_deserializer.as_deref(),
                None => field_deserializer(sub),
            };
            // Collection fields (list, map) are emitted as a bare `Vec<T>` /
            // `HashMap<K, V>`, defaulting to empty: VoIP.ms signals an empty
            // collection by omitting the field (or via an `is_empty` status that
            // strips the subtree), so absent and empty carry the same meaning --
            // an `Option` would only add a never-actionable `None`. The
            // name-based table only retypes scalars, so an override on a
            // collection field is a per-struct one that retypes the collection
            // itself and stays bare too.
            let bare_collection = matches!(sub, Shape::List(_) | Shape::Map(_));
            let field_ty = if bare_collection {
                rust_ty
            } else {
                format!("Option<{rust_ty}>")
            };
            body.push_str(&render_field_doc(
                override_.and_then(|o| o.response_doc.as_deref()),
            ));
            let attrs = render_field_attrs(deser);
            if rust_ident.trim_start_matches("r#") == *fname {
                body.push_str(&attrs);
                body.push_str(&format!("    pub {rust_ident}: {field_ty},\n"));
            } else {
                body.push_str("    #[serde(default");
                if let Some(d) = deser {
                    body.push_str(&format!(", deserialize_with = \"{d}\""));
                }

                body.push_str(&format!(", rename = \"{fname}\")]\n"));
                body.push_str(&format!("    pub {rust_ident}: {field_ty},\n"));
            }
        }

        body.push_str("}\n");
        self.structs.push(body);
    }

    /// Type to use for a field inside a record/list. Side effect: if
    /// the field is itself an Object or a List-of-Object, a child
    /// struct is emitted first.
    fn field_type(&mut self, parent: &str, fname: &str, shape: &Shape) -> String {
        match shape {
            Shape::Scalar { .. } => self.scalar_rust_type(shape),
            Shape::Object(_) => {
                let child = nested_type_name(parent, fname);
                self.emit_struct(&child, shape);
                child
            }

            Shape::List(inner) => {
                let elem_ty = match &**inner {
                    Shape::Scalar { .. } => self.element_scalar_type(parent, fname, inner),
                    Shape::Object(_) => {
                        let child = element_type_name(parent, fname);
                        self.emit_struct(&child, inner);
                        child
                    }
                    Shape::List(_) | Shape::Map(_) => {
                        let child = element_type_name(parent, fname);
                        self.emit_struct(&child, inner);
                        child
                    }
                };

                format!("Vec<{elem_ty}>")
            }

            Shape::Map(value) => {
                let value_ty = match &**value {
                    Shape::Scalar { .. } => self.scalar_rust_type(value),
                    Shape::Object(_) | Shape::List(_) | Shape::Map(_) => {
                        let child = element_type_name(parent, fname);
                        self.emit_struct(&child, value);
                        child
                    }
                };

                format!("std::collections::HashMap<String, {value_ty}>")
            }
        }
    }

    /// The Rust type for a scalar sitting *inside* a list or a map.
    ///
    /// A bare element cannot be a date. The date scalars render as
    /// `voip_ms::Reported<T>`, whose only job is to hold a value the field
    /// deserializer could not parse, so it carries no `Deserialize` of its
    /// own -- and `deserialize_vec_from_single_or_seq` and
    /// `deserialize_map` both require the element to have one.
    /// Emitting it anyway writes a `src/generated.rs` that does not compile,
    /// which reaches the next person as a build error in a file they are told
    /// not to hand-edit.
    ///
    /// Nothing in the docs returns one today. A refresh that does needs the
    /// wrapper taught to deserialize, or the element left bare and the
    /// tolerance given up for it -- a decision, not a default, which is why
    /// this refuses rather than guesses.
    fn element_scalar_type(&mut self, parent: &str, fname: &str, shape: &Shape) -> String {
        let ty = self.scalar_rust_type(shape);
        if ty.starts_with("crate::Reported<") {
            self.unsupported.push(format!(
                "{parent}.{fname} is a collection of dates, whose element would be \
                 `{ty}` -- a type with no `Deserialize`, so the emitted code would \
                 not compile. Teach `Reported` to deserialize, or type this field \
                 by hand in the overrides."
            ));
        }

        ty
    }

    fn scalar_rust_type(&self, shape: &Shape) -> String {
        match shape {
            Shape::Scalar { ty, .. } => match ty {
                ScalarTy::Integer => "u64".into(),
                ScalarTy::Decimal => "rust_decimal::Decimal".into(),
                ScalarTy::BoolYn | ScalarTy::Bool01 => "bool".into(),
                ScalarTy::Date => "crate::Reported<jiff::civil::Date>".into(),
                ScalarTy::DateTime => "crate::Reported<jiff::civil::DateTime>".into(),
                ScalarTy::String | ScalarTy::Empty => "String".into(),
            },
            _ => "serde_json::Value".into(),
        }
    }
}

fn render_field_doc(doc: Option<&str>) -> String {
    doc.into_iter()
        .flat_map(str::lines)
        .map(|line| format!("{}\n", format!("    /// {line}").trim_end()))
        .collect()
}

fn render_field_attrs(deser: Option<&str>) -> String {
    match deser {
        None => "    #[serde(default)]\n".into(),
        Some(d) => format!("    #[serde(default, deserialize_with = \"{d}\")]\n"),
    }
}

/// The `deserialize_with` a response field uses given its shape: scalars get
/// their type-coercing helper; lists get the single-or-sequence helper (VoIP.ms
/// returns a one-row list as a bare object); objects deserialize structurally.
fn field_deserializer(shape: &Shape) -> Option<&'static str> {
    match shape {
        Shape::List(_) => Some("crate::responses::deserialize_vec_from_single_or_seq"),
        Shape::Map(_) => Some("crate::responses::deserialize_map"),
        _ => scalar_deserializer(shape),
    }
}

fn scalar_deserializer(shape: &Shape) -> Option<&'static str> {
    let Shape::Scalar { ty, .. } = shape else {
        return None;
    };

    match ty {
        ScalarTy::Integer => Some("crate::responses::deserialize_opt_u64_from_string_or_number"),
        ScalarTy::Decimal => {
            Some("crate::responses::deserialize_opt_decimal_from_string_or_number")
        }
        ScalarTy::BoolYn | ScalarTy::Bool01 => {
            Some("crate::responses::deserialize_opt_bool_from_string_number_or_yn")
        }
        ScalarTy::Date => Some("crate::responses::deserialize_opt_reported_date"),
        ScalarTy::DateTime => Some("crate::responses::deserialize_opt_reported_datetime"),
        ScalarTy::String | ScalarTy::Empty => {
            Some("crate::responses::deserialize_opt_string_from_string_number_or_bool")
        }
    }
}

fn nested_type_name(parent: &str, fname: &str) -> String {
    let acronyms = acronyms_sorted();
    format!("{parent}{}", camel_to_pascal(fname, &acronyms))
}

fn element_type_name(parent: &str, fname: &str) -> String {
    let acronyms = acronyms_sorted();
    let singular = singularize(fname, &acronyms);
    format!("{parent}{}", camel_to_pascal(&singular, &acronyms))
}

/// Naive English singularizer good enough for the field names VoIP.ms
/// uses (`dids` → `did`, `members` → `member`, `entries` → `entry`).
///
/// Preserves words whose lowercase form is itself an acronym chain
/// (e.g. `sms`, `mms`) so they aren't stripped to a non-acronym stem
/// (`sm`, `mm`).
fn singularize(s: &str, acronyms: &[&'static str]) -> String {
    let lower = s.to_ascii_lowercase();

    if let Some(stem) = s.strip_suffix("ies") {
        return format!("{stem}y");
    }

    // Words ending in -sses (addresses, classes, businesses) drop just "es"
    // to yield -ss. Plain "-ses" without the double s is usually
    // "<vowel>se" + "s" (phrases, houses, uses) and the trailing "s"
    // strip below handles it correctly.
    if lower.ends_with("sses")
        && let Some(stem) = s.strip_suffix("es")
    {
        return stem.to_string();
    }

    // Words ending in -xes / -zes / -ches / -shes drop the full "es"
    // (faxes → fax, boxes → box, matches → match, dishes → dish).
    if (lower.ends_with("xes")
        || lower.ends_with("zes")
        || lower.ends_with("ches")
        || lower.ends_with("shes"))
        && let Some(stem) = s.strip_suffix("es")
    {
        return stem.to_string();
    }

    if let Some(stem) = s.strip_suffix('s')
        && !stem.is_empty()
    {
        let stem_lower = stem.to_ascii_lowercase();
        let full_is_acronym = crate::decompose_into_acronyms(acronyms, &lower).is_some();
        let stem_is_acronym = crate::decompose_into_acronyms(acronyms, &stem_lower).is_some();
        if full_is_acronym && !stem_is_acronym {
            return s.to_string();
        }

        return stem.to_string();
    }

    s.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn datetime() -> Shape {
        Shape::Scalar {
            ty: ScalarTy::DateTime,
            sample: "2026-09-16 15:14:35".into(),
        }
    }

    fn text() -> Shape {
        Shape::Scalar {
            ty: ScalarTy::String,
            sample: "success".into(),
        }
    }

    fn object(fields: &[(&str, Shape)]) -> Shape {
        Shape::Object(
            fields
                .iter()
                .map(|(n, s)| ((*n).to_string(), s.clone()))
                .collect(),
        )
    }

    #[test]
    fn names_a_timestamp_in_a_list_of_records() {
        let shape = object(&[
            ("status", text()),
            (
                "cdr",
                Shape::List(Box::new(object(&[("date", datetime())]))),
            ),
        ]);
        let found = timestamp_fields("getCDR", &shape).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].struct_path, "GetCDRResponseCDR.date");
        assert_eq!(found[0].json_path, "/cdr/*/date");
    }

    #[test]
    fn names_a_timestamp_on_the_response_itself() {
        let shape = object(&[("status", text()), ("date", datetime())]);
        let found = timestamp_fields("getCDR", &shape).unwrap();
        assert_eq!(found[0].struct_path, "GetCDRResponse.date");
        assert_eq!(found[0].json_path, "/date");
    }

    #[test]
    fn names_a_scalar_response_under_the_field_it_is_emitted_as() {
        // `emit_struct` promotes a scalar response to `{ value: T }`.
        let found = timestamp_fields("getCDR", &datetime()).unwrap();
        assert_eq!(found[0].struct_path, "GetCDRResponse.value");
        assert_eq!(found[0].json_path, "/value");
    }

    #[test]
    fn names_a_timestamp_in_a_list_response() {
        // `emit_struct` promotes a list response to `{ items: Vec<T> }`.
        let shape = Shape::List(Box::new(object(&[("date", datetime())])));
        let found = timestamp_fields("getCDR", &shape).unwrap();
        assert_eq!(found[0].struct_path, "GetCDRResponseItem.date");
        assert_eq!(found[0].json_path, "/items/*/date");
    }

    #[test]
    fn rejects_a_list_of_bare_timestamps_at_the_path_they_sit_on() {
        let shape = object(&[("dates", Shape::List(Box::new(datetime())))]);
        let error = timestamp_fields("getCDR", &shape).unwrap_err();
        assert!(error.contains("at `/dates/*`"), "{error}");
    }

    #[test]
    fn rejects_a_nested_collection_at_the_path_it_sits_on() {
        let shape = object(&[(
            "x",
            Shape::List(Box::new(Shape::List(Box::new(object(&[(
                "date",
                datetime(),
            )]))))),
        )]);
        let error = timestamp_fields("getCDR", &shape).unwrap_err();
        assert!(error.contains("at `/x/*`"), "{error}");
    }

    #[test]
    fn ignores_a_response_with_no_timestamp() {
        let shape = object(&[
            ("status", text()),
            ("media", Shape::List(Box::new(text()))),
            ("codes", Shape::Map(Box::new(text()))),
        ]);
        assert!(timestamp_fields("getCDR", &shape).unwrap().is_empty());
    }

    #[test]
    fn ignores_an_unnameable_shape_that_holds_no_timestamp() {
        // Only a timestamp the walk cannot name is worth stopping the run for;
        // these shapes have nothing in them to get wrong.
        let shape = object(&[
            (
                "media",
                Shape::List(Box::new(Shape::List(Box::new(text())))),
            ),
            ("codes", Shape::Map(Box::new(Shape::List(Box::new(text()))))),
            ("dates", Shape::Map(Box::new(text()))),
        ]);
        assert!(timestamp_fields("getCDR", &shape).unwrap().is_empty());
    }

    // The rest are shapes that must fail the run rather than emit a field the
    // offset would be silently dropped for.

    #[test]
    fn rejects_a_timestamp_nested_two_collections_deep() {
        let shape = object(&[(
            "x",
            Shape::List(Box::new(Shape::List(Box::new(object(&[(
                "date",
                datetime(),
            )]))))),
        )]);
        let error = timestamp_fields("getCDR", &shape).unwrap_err();
        assert!(error.contains("nests a collection"), "{error}");
    }

    #[test]
    fn rejects_a_list_of_bare_timestamps() {
        let shape = object(&[("dates", Shape::List(Box::new(datetime())))]);
        let error = timestamp_fields("getCDR", &shape).unwrap_err();
        assert!(error.contains("bare timestamp"), "{error}");
    }

    #[test]
    fn rejects_a_map_whose_values_carry_a_timestamp() {
        let shape = object(&[(
            "byId",
            Shape::Map(Box::new(object(&[("date", datetime())]))),
        )]);
        let error = timestamp_fields("getCDR", &shape).unwrap_err();
        assert!(
            error.contains("is a map whose values carry a timestamp"),
            "{error}"
        );
    }

    #[test]
    fn rejects_a_map_of_bare_timestamps_naming_the_map() {
        let shape = object(&[("byId", Shape::Map(Box::new(datetime())))]);
        let error = timestamp_fields("getCDR", &shape).unwrap_err();
        assert!(error.contains("byId is a map"), "{error}");
    }

    /// Emit `shape` with `path` overridden, as `cmd_gen` does for a timestamp
    /// [`timestamp_fields`] named.
    fn emit_with_override(shape: &Shape, path: &str) -> String {
        let table = crate::field_overrides::Table::with_builtins();
        let per_struct = BTreeMap::from([(
            path.to_string(),
            crate::field_overrides::record_listing_timestamp_override(),
        )]);
        let skip = Default::default();
        let resolver = Resolver {
            table: &table,
            per_struct: &per_struct,
            skip: &skip,
        };
        let responses = BTreeMap::from([("getCDR".to_string(), shape.clone())]);
        emit_response_structs(
            &["getCDR".to_string()],
            &Default::default(),
            &responses,
            &resolver,
            &mut Default::default(),
        )
        .expect("the fixtures here emit no unsupported shape")
    }

    /// A list of dates would emit `Vec<voip_ms::Reported<..>>`, whose element
    /// has no `Deserialize`. Nothing returns one today, so this is the tripwire
    /// for the docs refresh that does -- refusing here beats writing a
    /// `src/generated.rs` that does not compile.
    #[test]
    fn a_collection_of_dates_is_refused_rather_than_emitted() {
        let shape = object(&[("dates", Shape::List(Box::new(datetime())))]);
        let table = crate::field_overrides::Table::with_builtins();
        let per_struct = BTreeMap::new();
        let skip = Default::default();
        let resolver = Resolver {
            table: &table,
            per_struct: &per_struct,
            skip: &skip,
        };
        let responses = BTreeMap::from([("getThing".to_string(), shape)]);
        let err = emit_response_structs(
            &["getThing".to_string()],
            &Default::default(),
            &responses,
            &resolver,
            &mut Default::default(),
        )
        .unwrap_err();
        assert!(err.contains("collection of dates"), "{err}");
    }

    // The walk naming a field is only half of it: the emitter has to apply the
    // override to the same field, or the type keeps the raw form while
    // `call_zoned` rewrites the value under it and every typed call fails.

    #[test]
    fn emits_the_override_on_a_record_field() {
        let shape = object(&[(
            "cdr",
            Shape::List(Box::new(object(&[("date", datetime())]))),
        )]);
        let found = timestamp_fields("getCDR", &shape).unwrap();
        let emitted = emit_with_override(&shape, &found[0].struct_path);
        assert!(
            emitted.contains("pub date: Option<crate::Reported<crate::WallClock>>"),
            "{emitted}"
        );
        assert!(
            emitted.contains("deserialize_opt_record_listing_timestamp"),
            "{emitted}"
        );
    }

    #[test]
    fn emits_the_override_on_a_promoted_scalar_response() {
        let found = timestamp_fields("getCDR", &datetime()).unwrap();
        let emitted = emit_with_override(&datetime(), &found[0].struct_path);
        assert!(
            emitted.contains("pub value: Option<crate::Reported<crate::WallClock>>"),
            "{emitted}"
        );
        assert!(
            emitted.contains("deserialize_opt_record_listing_timestamp"),
            "{emitted}"
        );
    }

    #[test]
    fn emits_the_override_on_a_promoted_list_response() {
        // The struct the walk names has to be the struct the emitter emits: a
        // singularized `Item` against an emitted `Items` resolves to neither,
        // and the field keeps the raw type while `call_zoned` rewrites under it.
        let shape = Shape::List(Box::new(object(&[("date", datetime())])));
        let found = timestamp_fields("getCDR", &shape).unwrap();
        let emitted = emit_with_override(&shape, &found[0].struct_path);
        assert!(
            emitted.contains("pub items: Vec<GetCDRResponseItem>"),
            "{emitted}"
        );
        assert!(
            emitted.contains("pub date: Option<crate::Reported<crate::WallClock>>"),
            "{emitted}"
        );
        assert!(
            emitted.contains("deserialize_opt_record_listing_timestamp"),
            "{emitted}"
        );
    }
}
