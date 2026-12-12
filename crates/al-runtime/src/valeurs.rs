//! Les tuyaux : conversion entre JSON et valeurs WIT, guidée par le type WIT.
//!
//! L'entrée JSON est confrontée au type déclaré par le contrat : un champ en trop,
//! un champ manquant ou un mauvais type est refusé avant d'entrer dans la brique.

use serde_json::{Map, Value, json};
use wasmtime::component::{Type, Val, types};

/// Où se trouve l'erreur dans la valeur (`qui.langue`).
fn chemin(parent: &str, enfant: &str) -> String {
    if parent.is_empty() {
        enfant.to_owned()
    } else {
        format!("{parent}.{enfant}")
    }
}

fn entier<T: TryFrom<i64> + TryFrom<u64>>(v: &Value, ou: &str) -> Result<T, String> {
    let hors = || format!("{ou} : entier hors limites ou invalide ({v})");
    if let Some(i) = v.as_i64() {
        return T::try_from(i).map_err(|_| hors());
    }
    if let Some(u) = v.as_u64() {
        return T::try_from(u).map_err(|_| hors());
    }
    Err(hors())
}

/// JSON → valeur WIT du type `ty`.
pub(crate) fn vers_val(v: &Value, ty: &Type, ou: &str) -> Result<Val, String> {
    let attendu = |quoi: &str| format!("{ou} : attendu {quoi}, reçu {v}");
    Ok(match ty {
        Type::Bool => Val::Bool(v.as_bool().ok_or_else(|| attendu("un booléen"))?),
        Type::S8 => Val::S8(entier(v, ou)?),
        Type::U8 => Val::U8(entier(v, ou)?),
        Type::S16 => Val::S16(entier(v, ou)?),
        Type::U16 => Val::U16(entier(v, ou)?),
        Type::S32 => Val::S32(entier(v, ou)?),
        Type::U32 => Val::U32(entier(v, ou)?),
        Type::S64 => Val::S64(entier(v, ou)?),
        Type::U64 => Val::U64(entier(v, ou)?),
        Type::Float32 => {
            let f = v.as_f64().ok_or_else(|| attendu("un nombre"))?;
            #[allow(clippy::cast_possible_truncation)]
            let f32 = f as f32;
            if !f32.is_finite() {
                return Err(attendu("un nombre dans les limites d'un f32"));
            }
            Val::Float32(f32)
        }
        Type::Float64 => Val::Float64(v.as_f64().ok_or_else(|| attendu("un nombre"))?),
        Type::Char => {
            let s = v.as_str().ok_or_else(|| attendu("un caractère"))?;
            let mut it = s.chars();
            match (it.next(), it.next()) {
                (Some(c), None) => Val::Char(c),
                _ => return Err(attendu("un seul caractère")),
            }
        }
        Type::String => Val::String(v.as_str().ok_or_else(|| attendu("une chaîne"))?.to_owned()),
        Type::List(l) => {
            let elements = v.as_array().ok_or_else(|| attendu("une liste"))?;
            Val::List(
                elements
                    .iter()
                    .enumerate()
                    .map(|(i, e)| vers_val(e, &l.ty(), &format!("{ou}[{i}]")))
                    .collect::<Result<_, _>>()?,
            )
        }
        Type::Record(r) => record(v, r, ou)?,
        Type::Tuple(t) => tuple(v, t, ou)?,
        Type::Enum(e) => {
            let nom = v.as_str().ok_or_else(|| attendu("un nom de cas"))?;
            if !e.names().any(|n| n == nom) {
                let cas: Vec<_> = e.names().collect();
                return Err(format!("{ou} : `{nom}` n'est pas l'un de {cas:?}"));
            }
            Val::Enum(nom.to_owned())
        }
        Type::Flags(f) => drapeaux(v, f, ou)?,
        Type::Option(o) if matches!(o.ty(), Type::Option(_)) => {
            return Err(format!(
                "{ou} : option<option<…>> n'est pas pris en charge par les tuyaux"
            ));
        }
        Type::Option(o) => match v {
            Value::Null => Val::Option(None),
            _ => Val::Option(Some(Box::new(vers_val(v, &o.ty(), ou)?))),
        },
        Type::Variant(var) => {
            let (nom, charge) = cas_unique(v, ou)?;
            let cas = var
                .cases()
                .find(|c| c.name == nom)
                .ok_or_else(|| format!("{ou} : cas inconnu `{nom}`"))?;
            Val::Variant(
                nom.to_owned(),
                charge_vers_val(charge, cas.ty.as_ref(), &chemin(ou, nom))?,
            )
        }
        Type::Result(r) => {
            let (nom, charge) = cas_unique(v, ou)?;
            match nom {
                "ok" => Val::Result(Ok(charge_vers_val(
                    charge,
                    r.ok().as_ref(),
                    &chemin(ou, "ok"),
                )?)),
                "err" => Val::Result(Err(charge_vers_val(
                    charge,
                    r.err().as_ref(),
                    &chemin(ou, "err"),
                )?)),
                _ => return Err(format!("{ou} : attendu {{\"ok\": …}} ou {{\"err\": …}}")),
            }
        }
        autre => {
            return Err(format!(
                "{ou} : type WIT {autre:?} non pris en charge par les tuyaux"
            ));
        }
    })
}

fn record(v: &Value, r: &types::Record, ou: &str) -> Result<Val, String> {
    let objet = v
        .as_object()
        .ok_or_else(|| format!("{ou} : attendu un objet, reçu {v}"))?;
    let champs: Vec<_> = r.fields().collect();
    if let Some(inconnu) = objet.keys().find(|k| !champs.iter().any(|c| c.name == *k)) {
        return Err(format!("{} : champ inconnu", chemin(ou, inconnu)));
    }
    let valeurs = champs
        .iter()
        .map(|c| {
            let ici = chemin(ou, c.name);
            let valeur = objet
                .get(c.name)
                .ok_or_else(|| format!("{ici} : champ manquant"))?;
            Ok((c.name.to_owned(), vers_val(valeur, &c.ty, &ici)?))
        })
        .collect::<Result<_, String>>()?;
    Ok(Val::Record(valeurs))
}

fn tuple(v: &Value, t: &types::Tuple, ou: &str) -> Result<Val, String> {
    let elements = v
        .as_array()
        .ok_or_else(|| format!("{ou} : attendu une liste (tuple), reçu {v}"))?;
    let types: Vec<_> = t.types().collect();
    if elements.len() != types.len() {
        return Err(format!("{ou} : attendu {} éléments, reçu {v}", types.len()));
    }
    let valeurs = elements
        .iter()
        .zip(&types)
        .enumerate()
        .map(|(i, (e, t))| vers_val(e, t, &format!("{ou}[{i}]")))
        .collect::<Result<_, _>>()?;
    Ok(Val::Tuple(valeurs))
}

fn drapeaux(v: &Value, f: &types::Flags, ou: &str) -> Result<Val, String> {
    let noms = v
        .as_array()
        .ok_or_else(|| format!("{ou} : attendu une liste de drapeaux, reçu {v}"))?;
    let mut drapeaux = Vec::new();
    for n in noms {
        let n = n
            .as_str()
            .ok_or_else(|| format!("{ou} : attendu des noms de drapeaux, reçu {v}"))?;
        if !f.names().any(|x| x == n) {
            return Err(format!("{ou} : drapeau inconnu `{n}`"));
        }
        drapeaux.push(n.to_owned());
    }
    Ok(Val::Flags(drapeaux))
}

/// `{"cas": charge}` : un objet à une seule clé.
fn cas_unique<'a>(v: &'a Value, ou: &str) -> Result<(&'a str, &'a Value), String> {
    match v.as_object() {
        Some(o) if o.len() == 1 => {
            let (k, c) = o.iter().next().expect("une clé");
            Ok((k.as_str(), c))
        }
        _ => Err(format!(
            "{ou} : attendu un objet à une seule clé {{\"cas\": …}}, reçu {v}"
        )),
    }
}

fn charge_vers_val(
    charge: &Value,
    ty: Option<&Type>,
    ou: &str,
) -> Result<Option<Box<Val>>, String> {
    match ty {
        Some(t) => Ok(Some(Box::new(vers_val(charge, t, ou)?))),
        None if charge.is_null() => Ok(None),
        None => Err(format!("{ou} : ce cas n'a pas de charge, attendu null")),
    }
}

/// Le type peut-il traverser un tuyau ? Refuse les ressources, flux, futurs et
/// les options imbriquées (ambiguës en JSON).
pub(crate) fn pris_en_charge(ty: &Type) -> Result<(), String> {
    let charge = |t: Option<Type>| t.as_ref().map_or(Ok(()), pris_en_charge);
    match ty {
        Type::Bool
        | Type::S8
        | Type::U8
        | Type::S16
        | Type::U16
        | Type::S32
        | Type::U32
        | Type::S64
        | Type::U64
        | Type::Float32
        | Type::Float64
        | Type::Char
        | Type::String
        | Type::Enum(_)
        | Type::Flags(_) => Ok(()),
        Type::List(l) => pris_en_charge(&l.ty()),
        Type::Record(r) => r.fields().try_for_each(|c| pris_en_charge(&c.ty)),
        Type::Tuple(t) => t.types().try_for_each(|t| pris_en_charge(&t)),
        Type::Variant(v) => v.cases().try_for_each(|c| charge(c.ty)),
        Type::Option(o) if matches!(o.ty(), Type::Option(_)) => Err("option<option<…>>".to_owned()),
        Type::Option(o) => pris_en_charge(&o.ty()),
        Type::Result(r) => charge(r.ok()).and(charge(r.err())),
        autre => Err(format!("{autre:?}")),
    }
}

/// Valeur WIT → JSON. Forme symétrique de [`vers_val`].
pub(crate) fn vers_json(v: &Val) -> Result<Value, String> {
    let charge = |c: &Option<Box<Val>>| c.as_deref().map_or(Ok(Value::Null), vers_json);
    let nombre = |f: f64| {
        serde_json::Number::from_f64(f)
            .map(Value::Number)
            .ok_or_else(|| format!("nombre non fini {f}"))
    };
    Ok(match v {
        Val::Bool(b) => json!(b),
        Val::S8(i) => json!(i),
        Val::U8(i) => json!(i),
        Val::S16(i) => json!(i),
        Val::U16(i) => json!(i),
        Val::S32(i) => json!(i),
        Val::U32(i) => json!(i),
        Val::S64(i) => json!(i),
        Val::U64(i) => json!(i),
        Val::Float32(f) => nombre(f64::from(*f))?,
        Val::Float64(f) => nombre(*f)?,
        Val::Char(c) => json!(c.to_string()),
        Val::String(s) => json!(s),
        Val::List(l) | Val::Tuple(l) | Val::FixedLengthList(l) => {
            Value::Array(l.iter().map(vers_json).collect::<Result<_, _>>()?)
        }
        Val::Record(champs) => Value::Object(
            champs
                .iter()
                .map(|(k, v)| Ok((k.clone(), vers_json(v)?)))
                .collect::<Result<Map<_, _>, String>>()?,
        ),
        Val::Enum(nom) => json!(nom),
        Val::Flags(noms) => json!(noms),
        Val::Option(o) => charge(o)?,
        Val::Variant(nom, c) => json!({ nom: charge(c)? }),
        Val::Result(Ok(c)) => json!({ "ok": charge(c)? }),
        Val::Result(Err(c)) => json!({ "err": charge(c)? }),
        autre => return Err(format!("valeur {autre:?} non prise en charge")),
    })
}

/// Le schéma JSON (draft 2020-12) d'un type WIT, dans la forme des tuyaux.
/// À n'appeler que sur un type accepté par [`pris_en_charge`].
pub(crate) fn schema(ty: &Type) -> Value {
    let entier = |min: i128, max: i128| json!({"type": "integer", "minimum": min, "maximum": max});
    let charge = |t: Option<Type>| t.as_ref().map_or(json!({"type": "null"}), schema);
    match ty {
        Type::Bool => json!({"type": "boolean"}),
        Type::S8 => entier(i8::MIN.into(), i8::MAX.into()),
        Type::U8 => entier(0, u8::MAX.into()),
        Type::S16 => entier(i16::MIN.into(), i16::MAX.into()),
        Type::U16 => entier(0, u16::MAX.into()),
        Type::S32 => entier(i32::MIN.into(), i32::MAX.into()),
        Type::U32 => entier(0, u32::MAX.into()),
        Type::S64 => entier(i64::MIN.into(), i64::MAX.into()),
        Type::U64 => entier(0, u64::MAX.into()),
        Type::Float32 | Type::Float64 => json!({"type": "number"}),
        Type::Char => json!({"type": "string", "minLength": 1, "maxLength": 1}),
        Type::String => json!({"type": "string"}),
        Type::List(l) => json!({"type": "array", "items": schema(&l.ty())}),
        Type::Record(r) => {
            let champs: Vec<_> = r.fields().collect();
            json!({
                "type": "object",
                "properties": champs.iter().map(|c| (c.name.to_owned(), schema(&c.ty))).collect::<Map<_, _>>(),
                "required": champs.iter().map(|c| c.name).collect::<Vec<_>>(),
                "additionalProperties": false,
            })
        }
        Type::Tuple(t) => {
            let types: Vec<_> = t.types().map(|t| schema(&t)).collect();
            json!({"type": "array", "prefixItems": types, "minItems": types.len(), "maxItems": types.len()})
        }
        Type::Enum(e) => json!({"type": "string", "enum": e.names().collect::<Vec<_>>()}),
        Type::Flags(f) => json!({
            "type": "array",
            "items": {"type": "string", "enum": f.names().collect::<Vec<_>>()},
            "uniqueItems": true,
        }),
        Type::Option(o) => json!({"anyOf": [{"type": "null"}, schema(&o.ty())]}),
        Type::Variant(v) => {
            json!({"oneOf": v.cases().map(|c| cas(c.name, &charge(c.ty))).collect::<Vec<_>>()})
        }
        Type::Result(r) => {
            json!({"oneOf": [cas("ok", &charge(r.ok())), cas("err", &charge(r.err()))]})
        }
        autre => unreachable!("type {autre:?} refusé par pris_en_charge"),
    }
}

fn cas(nom: &str, charge: &Value) -> Value {
    json!({
        "type": "object",
        "properties": { nom: charge },
        "required": [nom],
        "additionalProperties": false,
    })
}
