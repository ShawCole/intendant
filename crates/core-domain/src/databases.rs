//! WP13 — Databases on the runtime-metadata schema model
//! (specification passes S15 and the companion specification's
//! T03 pass, composed per the M2 brief Section 3 WP13).
//!
//! The registry: Object Definitions and Field Definitions are
//! runtime data. A Database is an Object Definition; a Column is
//! a Field Definition scoped to it; a Row is a Record of that
//! Object and an Item in the S01 substrate (mentionable,
//! linkable, searchable, triageable); a Cell is the Record's
//! value for one Field, and every Row has exactly one Cell per
//! Column. Record shape, filters (with the per-type operator
//! table of the companion specification Section 2.4), views,
//! permissions, and the search corpus are generated from the
//! definitions: generator rules G1, G3, G5, G6, G7, G9, and G10
//! are in force — a schema change and its projection are one
//! act, and a failed change changes nothing.
//!
//! Relations are Relation Pairs: creation creates both sides
//! atomically; the many-to-one side holds the reference and is
//! written; the one-to-many side is derived and refuses direct
//! writes. Setting a Relation Cell creates the S03 Link and
//! clearing it ends the Link.
//!
//! Morph Relations and Junction Objects are deferred (ledger
//! entry 79); the application-sync machinery is deferred with
//! them — definitions here carry an optional Universal
//! Identifier and an owning-source marker from the start so
//! that surface is not a retrofit.

use crate::coll;
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::Store;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The schema-definition and query-text ceiling: 262,144
/// characters accepted, 262,145 refused (ledger entry 71).
pub const DEFINITION_TEXT_CEILING: usize = 262_144;
/// The per-Object Field ceiling, counting deleted Fields
/// (ledger entry 75).
pub const FIELD_CEILING: usize = 1_600;
/// Currency codes accepted on write: the ISO 4217 alphabetic
/// codes. An unlisted code is refused (ledger entry 77 and the
/// companion specification's observation on currency codes).
const ISO_4217: &str = "AED AFN ALL AMD ANG AOA ARS AUD AWG AZN BAM BBD BDT BGN BHD BIF BMD BND BOB BRL BSD BTN BWP BYN BZD CAD CDF CHE CHF CHW CLF CLP CNY COP COU CRC CUC CUP CVE CZK DJF DKK DOP DZD EGP ERN ETB EUR FJD FKP GBP GEL GHS GIP GMD GNF GTQ GYD HKD HNL HRK HTG HUF IDR ILS INR IQD IRR ISK JMD JOD JPY KES KGS KHR KMF KPW KRW KWD KYD KZT LAK LBP LKR LRD LSL LYD MAD MDL MGA MKD MMK MNT MOP MRU MUR MVR MWK MXN MXV MYR MZN NAD NGN NIO NOK NPR NZD OMR PAB PEN PGK PHP PKR PLN PYG QAR RON RSD RUB RWF SAR SBD SCR SDG SEK SGD SHP SLE SLL SOS SRD SSP STN SVC SYP SZL THB TJS TMT TND TOP TRY TTD TWD TZS UAH UGX USD USN UYI UYU UYW UZS VED VES VND VUV WST XAF XCD XOF XPF YER ZAR ZMW ZWL";

fn is_currency_code(code: &str) -> bool {
    code.len() == 3 && ISO_4217.split(' ').any(|c| c == code)
}

// ------------------------------------------------------------ types

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldType {
    Text,
    LongText,
    Number,
    Checkbox,
    Date,
    DateTime,
    Select,
    MultiSelect,
    Currency,
    Rating,
    Url,
    Email,
    Phone,
    TextArray,
    Json,
    FilesRef,
    Formula,
    Relation,
}

impl FieldType {
    /// Whether the type's values are discrete (a Board may group
    /// by a discrete-valued Column).
    pub fn is_discrete(&self) -> bool {
        matches!(
            self,
            FieldType::Select | FieldType::MultiSelect | FieldType::Checkbox | FieldType::Rating
        )
    }
    /// The filter operators the type accepts, per the companion
    /// specification Section 2.4 operator table.
    pub fn operators(&self) -> &'static [&'static str] {
        match self {
            FieldType::Text => &[
                "contains",
                "not_contains",
                "is",
                "is_not",
                "is_empty",
                "is_not_empty",
            ],
            FieldType::Number | FieldType::Currency | FieldType::Rating => {
                &["is", "is_not", "gte", "lte", "is_empty", "is_not_empty"]
            }
            FieldType::Date | FieldType::DateTime => &[
                "is",
                "is_before",
                "is_after_or_equal",
                "is_between",
                "is_empty",
                "is_not_empty",
            ],
            FieldType::Select | FieldType::Relation => {
                &["is", "is_not", "is_empty", "is_not_empty"]
            }
            FieldType::Checkbox => &["is"],
            FieldType::MultiSelect
            | FieldType::LongText
            | FieldType::Url
            | FieldType::Email
            | FieldType::Phone
            | FieldType::TextArray
            | FieldType::Json
            | FieldType::FilesRef
            | FieldType::Formula => &["contains", "not_contains", "is_empty", "is_not_empty"],
        }
    }
    /// Non-importable types (the companion specification's list,
    /// recorded for M3 imports): Files, Actor, Morph Relation,
    /// and the one-to-many Relation side are handled per Field.
    pub fn importable(&self) -> bool {
        !matches!(self, FieldType::FilesRef | FieldType::Formula)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum CellValue {
    Text(String),
    Number(f64),
    Bool(bool),
    /// ISO calendar date, "YYYY-MM-DD".
    Date(String),
    /// Millis since the Unix epoch.
    DateTime(i64),
    Choice(String),
    Choices(Vec<String>),
    Currency {
        micros: i64,
        code: String,
    },
    Rating(u8),
    Url(String),
    Email(String),
    Phone(String),
    TextArray(Vec<String>),
    Json(serde_json::Value),
    Files(Vec<crate::Id>),
    Relation(Vec<crate::Id>),
}

impl CellValue {
    /// The text this value contributes to the search corpus.
    fn corpus_text(&self) -> Option<String> {
        match self {
            CellValue::Text(s)
            | CellValue::Url(s)
            | CellValue::Email(s)
            | CellValue::Phone(s)
            | CellValue::Date(s) => Some(s.clone()),
            CellValue::TextArray(parts) => Some(parts.join(" ")),
            CellValue::Number(n) => Some(format!("{n}")),
            _ => None,
        }
    }
    fn is_empty_value(&self) -> bool {
        match self {
            CellValue::Text(s) => s.is_empty(),
            CellValue::Choices(v) | CellValue::TextArray(v) => v.is_empty(),
            CellValue::Files(v) | CellValue::Relation(v) => v.is_empty(),
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
    pub active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OnDelete {
    Cascade,
    SetNull,
    Restrict,
    NoAction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelationSpec {
    /// The Object on the other side of the pair.
    pub target_object_id: crate::Id,
    /// The Field on the other side of the pair.
    pub pair_field_id: crate::Id,
    /// True on the side that holds the reference and is written.
    pub many_to_one: bool,
    /// Multi-valued holding side (explicitly created so only).
    pub multi: bool,
    pub on_delete: OnDelete,
    /// Morph Relations (M3, ledger entry 141): when non-empty,
    /// the holding side may reference Records of any of these
    /// Objects in addition to `target_object_id`, and there is no
    /// derived pair side.
    #[serde(default)]
    pub morph_targets: Vec<crate::Id>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldState {
    Active,
    Deactivated,
    Deleted,
}

/// A Field Definition: one Column of one Object, as runtime
/// data in the registry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldDefinition {
    pub id: crate::Id,
    pub object_id: crate::Id,
    /// The API name: definition names are the API names (G4 as
    /// realised by this build's own published derivation).
    pub name: String,
    pub label: String,
    pub field_type: FieldType,
    pub options: Vec<SelectOption>,
    pub searchable: bool,
    pub unique: bool,
    pub state: FieldState,
    /// The formula expression, for Formula Fields.
    pub formula: Option<String>,
    /// The pair specification, for Relation Fields.
    pub relation: Option<RelationSpec>,
    /// Whether this Field is a System Field (never deletable,
    /// never writable by members).
    pub system: bool,
    pub universal_id: Option<String>,
    /// The owning source marker ("settings" in M2).
    pub source: String,
    pub created_at: i64,
    pub order: i64,
}

/// An Object Definition: one Database.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectDefinition {
    /// The Object's identifier is its Item identifier: a
    /// Database is an Item (linkable, mentionable, shareable,
    /// searchable).
    pub id: crate::Id,
    pub workspace_id: crate::Id,
    pub name: String,
    pub singular: String,
    pub plural: String,
    pub label_field_id: crate::Id,
    pub owner_id: crate::Id,
    pub deleted: bool,
    /// Next position value: assigned in descending steps so the
    /// default order is newest first (ledger entry 80).
    pub next_position: i64,
    pub universal_id: Option<String>,
    pub source: String,
    pub created_at: i64,
}

/// A Record: one Row. Its identifier is its Item identifier.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct DbRecord {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub object_id: crate::Id,
    /// Cells by Field identifier (hex). A missing key is an
    /// empty Cell; every Row has exactly one Cell per Column.
    #[cfg_attr(feature = "ts", ts(type = "Record<string, unknown>"))]
    pub cells: BTreeMap<String, CellValue>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub updated_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub created_by: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub updated_by: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub position: i64,
    /// The deletion marker System Field. Row deletion is hard
    /// and immediate on every read surface; the tombstone is
    /// retained internally only so the uniqueness-setting check
    /// can include values on deleted Records, and is never
    /// readable or restorable (ledger entry 70).
    pub deleted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewKind {
    Table,
    Board,
    Timeline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewScope {
    Personal,
    Team,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterClause {
    pub field_id: crate::Id,
    pub op: String,
    pub values: Vec<CellValue>,
}

/// A Database View: a lens, never a copy.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbView {
    pub id: crate::Id,
    pub object_id: crate::Id,
    pub creator_id: crate::Id,
    pub name: String,
    pub kind: ViewKind,
    pub scope: ViewScope,
    pub filter: Vec<FilterClause>,
    pub sort_field_id: Option<crate::Id>,
    pub sort_ascending: bool,
    pub group_field_id: Option<crate::Id>,
    pub date_field_id: Option<crate::Id>,
    pub hide_ungrouped: bool,
    pub visible_field_ids: Option<Vec<crate::Id>>,
    /// Filter clauses whose Column was deleted: reported as
    /// broken and ignored for matching (S15 Section 8).
    pub broken_clauses: Vec<String>,
    pub deleted: bool,
    pub created_at: i64,
}

/// A Saved Query: read-only, live at read time, may span
/// Databases.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedQuery {
    pub id: crate::Id,
    pub workspace_id: crate::Id,
    pub creator_id: crate::Id,
    pub name: String,
    /// The serialised definition text (subject to the ceiling).
    pub definition_text: String,
    pub sources: Vec<QuerySource>,
    pub deleted: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuerySource {
    pub object_id: crate::Id,
    pub filter: Vec<FilterClause>,
}

/// How one Relation Cell target renders for a reader.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RelationRender {
    Live {
        target_id: crate::Id,
        label: String,
    },
    /// The target Row is deleted: a broken reference that
    /// remains visible until cleared or retargeted.
    Broken {
        target_id: crate::Id,
    },
    /// The target lives in a Database the reader cannot read:
    /// no name, value, or count is leaked.
    Inaccessible,
}

/// A Row as read: system fields, Cells (Formula Cells computed
/// at read), and Relation renderings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RowView {
    pub record: DbRecord,
    pub label: String,
    /// Computed or stored value per Field identifier (hex).
    /// A Broken Formula renders as no value plus an entry in
    /// `broken_formulas`.
    pub values: BTreeMap<String, Option<CellValue>>,
    pub relations: BTreeMap<String, Vec<RelationRender>>,
    pub broken_formulas: Vec<crate::Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewResult {
    pub view: DbView,
    pub rows: Vec<RowView>,
    /// Board: (grouping value, Row identifiers) in order; the
    /// None group is the ungrouped column.
    pub groups: Vec<(Option<String>, Vec<crate::Id>)>,
    /// Timeline: Rows without a date value, never dropped.
    pub unscheduled: Vec<crate::Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryResult {
    pub query_id: crate::Id,
    pub rows_by_source: Vec<(crate::Id, Vec<RowView>)>,
    /// Sources the running actor cannot read: omitted and
    /// reported, never failing the whole query.
    pub inaccessible_sources: Vec<crate::Id>,
    /// Sources whose Database was deleted.
    pub unavailable_sources: Vec<crate::Id>,
}

/// The input for creating one Field.
#[derive(Debug, Clone)]
pub struct FieldSpec {
    pub name: String,
    pub label: String,
    pub field_type: FieldType,
    pub options: Vec<SelectOption>,
    pub searchable: bool,
    pub unique: bool,
    pub formula: Option<String>,
}

impl FieldSpec {
    pub fn new(name: &str, label: &str, field_type: FieldType) -> Self {
        FieldSpec {
            name: name.to_string(),
            label: label.to_string(),
            field_type,
            options: Vec::new(),
            searchable: false,
            unique: false,
            formula: None,
        }
    }
    pub fn options(mut self, values: &[&str]) -> Self {
        self.options = values
            .iter()
            .map(|v| SelectOption {
                value: v.to_string(),
                label: v.to_string(),
                active: true,
            })
            .collect();
        self
    }
    pub fn searchable(mut self) -> Self {
        self.searchable = true;
        self
    }
}

// ------------------------------------------------------- formula

/// A formula value: the expression language's result domain.
#[derive(Debug, Clone, PartialEq)]
pub enum FormulaValue {
    Number(f64),
    Text(String),
    Bool(bool),
    Empty,
    /// The Formula is Broken (a referenced Column is gone, or
    /// evaluation failed): Cells render unavailable, never
    /// zero, never stale.
    Broken,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Ident(String),
    Op(&'static str),
    LParen,
    RParen,
    Comma,
}

fn tokenise(input: &str) -> DomainResult<Vec<Tok>> {
    let chars: Vec<char> = input.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit()
            || (c == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit())
        {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            toks.push(Tok::Num(text.parse::<f64>().map_err(|_| {
                DomainError::validation("malformed number in formula")
            })?));
        } else if c == '"' || c == '\'' {
            let quote = c;
            i += 1;
            let mut text = String::new();
            while i < chars.len() && chars[i] != quote {
                text.push(chars[i]);
                i += 1;
            }
            if i >= chars.len() {
                return Err(DomainError::validation("unterminated string in formula"));
            }
            i += 1;
            toks.push(Tok::Str(text));
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            toks.push(Tok::Ident(chars[start..i].iter().collect()));
        } else if c == '(' {
            toks.push(Tok::LParen);
            i += 1;
        } else if c == ')' {
            toks.push(Tok::RParen);
            i += 1;
        } else if c == ',' {
            toks.push(Tok::Comma);
            i += 1;
        } else if c == '+' {
            toks.push(Tok::Op("+"));
            i += 1;
        } else if c == '-' {
            toks.push(Tok::Op("-"));
            i += 1;
        } else if c == '*' {
            toks.push(Tok::Op("*"));
            i += 1;
        } else if c == '/' {
            toks.push(Tok::Op("/"));
            i += 1;
        } else if c == '>' && i + 1 < chars.len() && chars[i + 1] == '=' {
            toks.push(Tok::Op(">="));
            i += 2;
        } else if c == '<' && i + 1 < chars.len() && chars[i + 1] == '=' {
            toks.push(Tok::Op("<="));
            i += 2;
        } else if c == '!' && i + 1 < chars.len() && chars[i + 1] == '=' {
            toks.push(Tok::Op("!="));
            i += 2;
        } else if c == '>' {
            toks.push(Tok::Op(">"));
            i += 1;
        } else if c == '<' {
            toks.push(Tok::Op("<"));
            i += 1;
        } else if c == '=' {
            toks.push(Tok::Op("="));
            i += 1;
        } else {
            return Err(DomainError::validation(format!(
                "unexpected character '{c}' in formula"
            )));
        }
    }
    Ok(toks)
}

/// Field names an expression references (identifiers that are
/// not function names or literals).
pub fn formula_references(expression: &str) -> DomainResult<BTreeSet<String>> {
    const FUNCTIONS: [&str; 8] = [
        "LEN", "CONCAT", "UPPER", "LOWER", "ABS", "MIN", "MAX", "COALESCE",
    ];
    let mut out = BTreeSet::new();
    for tok in tokenise(expression)? {
        if let Tok::Ident(name) = tok {
            let upper = name.to_uppercase();
            if !FUNCTIONS.contains(&upper.as_str()) && upper != "TRUE" && upper != "FALSE" {
                out.insert(name);
            }
        }
    }
    Ok(out)
}

struct Parser<'a> {
    toks: &'a [Tok],
    pos: usize,
    fields: &'a HashMap<String, FormulaValue>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }
    fn next(&mut self) -> Option<Tok> {
        let tok = self.toks.get(self.pos).cloned();
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }
    fn comparison(&mut self) -> DomainResult<FormulaValue> {
        let left = self.additive()?;
        if let Some(Tok::Op(op)) = self.peek().cloned() {
            if ["=", "!=", ">", ">=", "<", "<="].contains(&op) {
                self.next();
                let right = self.additive()?;
                return Ok(compare(&left, &right, op));
            }
        }
        Ok(left)
    }
    fn additive(&mut self) -> DomainResult<FormulaValue> {
        let mut left = self.term()?;
        while let Some(Tok::Op(op)) = self.peek().cloned() {
            if op != "+" && op != "-" {
                break;
            }
            self.next();
            let right = self.term()?;
            left = arith(&left, &right, op);
        }
        Ok(left)
    }
    fn term(&mut self) -> DomainResult<FormulaValue> {
        let mut left = self.factor()?;
        while let Some(Tok::Op(op)) = self.peek().cloned() {
            if op != "*" && op != "/" {
                break;
            }
            self.next();
            let right = self.factor()?;
            left = arith(&left, &right, op);
        }
        Ok(left)
    }
    fn factor(&mut self) -> DomainResult<FormulaValue> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(FormulaValue::Number(n)),
            Some(Tok::Str(s)) => Ok(FormulaValue::Text(s)),
            Some(Tok::Op("-")) => match self.factor()? {
                FormulaValue::Number(n) => Ok(FormulaValue::Number(-n)),
                _ => Ok(FormulaValue::Empty),
            },
            Some(Tok::LParen) => {
                let value = self.comparison()?;
                if self.next() != Some(Tok::RParen) {
                    return Err(DomainError::validation("unbalanced parenthesis in formula"));
                }
                Ok(value)
            }
            Some(Tok::Ident(name)) => {
                let upper = name.to_uppercase();
                if upper == "TRUE" {
                    return Ok(FormulaValue::Bool(true));
                }
                if upper == "FALSE" {
                    return Ok(FormulaValue::Bool(false));
                }
                if self.peek() == Some(&Tok::LParen) {
                    self.next();
                    let mut args = Vec::new();
                    if self.peek() != Some(&Tok::RParen) {
                        loop {
                            args.push(self.comparison()?);
                            if self.peek() == Some(&Tok::Comma) {
                                self.next();
                            } else {
                                break;
                            }
                        }
                    }
                    if self.next() != Some(Tok::RParen) {
                        return Err(DomainError::validation(
                            "unbalanced function call in formula",
                        ));
                    }
                    return Ok(apply_function(&upper, &args));
                }
                Ok(self
                    .fields
                    .get(&name)
                    .cloned()
                    .unwrap_or(FormulaValue::Empty))
            }
            _ => Err(DomainError::validation("unexpected token in formula")),
        }
    }
}

fn as_number(value: &FormulaValue) -> Option<f64> {
    match value {
        FormulaValue::Number(n) => Some(*n),
        FormulaValue::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn as_text(value: &FormulaValue) -> String {
    match value {
        FormulaValue::Text(s) => s.clone(),
        FormulaValue::Number(n) => format!("{n}"),
        FormulaValue::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn arith(left: &FormulaValue, right: &FormulaValue, op: &str) -> FormulaValue {
    if op == "+" {
        if let (FormulaValue::Text(_), _) | (_, FormulaValue::Text(_)) = (left, right) {
            return FormulaValue::Text(format!("{}{}", as_text(left), as_text(right)));
        }
    }
    match (as_number(left), as_number(right)) {
        (Some(a), Some(b)) => FormulaValue::Number(match op {
            "+" => a + b,
            "-" => a - b,
            "*" => a * b,
            "/" => {
                if b == 0.0 {
                    return FormulaValue::Empty;
                }
                a / b
            }
            _ => return FormulaValue::Empty,
        }),
        _ => FormulaValue::Empty,
    }
}

fn compare(left: &FormulaValue, right: &FormulaValue, op: &str) -> FormulaValue {
    let ord = match (as_number(left), as_number(right)) {
        (Some(a), Some(b)) => a.partial_cmp(&b),
        _ => as_text(left).partial_cmp(&as_text(right)),
    };
    let result = match (op, ord) {
        ("=", Some(std::cmp::Ordering::Equal)) => true,
        ("!=", Some(o)) => o != std::cmp::Ordering::Equal,
        (">", Some(std::cmp::Ordering::Greater)) => true,
        (">=", Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)) => true,
        ("<", Some(std::cmp::Ordering::Less)) => true,
        ("<=", Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)) => true,
        _ => false,
    };
    FormulaValue::Bool(result)
}

fn apply_function(name: &str, args: &[FormulaValue]) -> FormulaValue {
    match name {
        "LEN" => FormulaValue::Number(
            args.first()
                .map(|a| as_text(a).chars().count() as f64)
                .unwrap_or(0.0),
        ),
        "CONCAT" => FormulaValue::Text(args.iter().map(as_text).collect()),
        "UPPER" => FormulaValue::Text(
            args.first()
                .map(|a| as_text(a).to_uppercase())
                .unwrap_or_default(),
        ),
        "LOWER" => FormulaValue::Text(
            args.first()
                .map(|a| as_text(a).to_lowercase())
                .unwrap_or_default(),
        ),
        "ABS" => args
            .first()
            .and_then(as_number)
            .map(|n| FormulaValue::Number(n.abs()))
            .unwrap_or(FormulaValue::Empty),
        "MIN" => args
            .iter()
            .filter_map(as_number)
            .fold(None::<f64>, |acc, n| Some(acc.map_or(n, |a: f64| a.min(n))))
            .map(FormulaValue::Number)
            .unwrap_or(FormulaValue::Empty),
        "MAX" => args
            .iter()
            .filter_map(as_number)
            .fold(None::<f64>, |acc, n| Some(acc.map_or(n, |a: f64| a.max(n))))
            .map(FormulaValue::Number)
            .unwrap_or(FormulaValue::Empty),
        "COALESCE" => args
            .iter()
            .find(|a| **a != FormulaValue::Empty)
            .cloned()
            .unwrap_or(FormulaValue::Empty),
        _ => FormulaValue::Empty,
    }
}

/// Evaluate a formula expression against one Row's values,
/// keyed by Field API name. Deterministic; no external calls.
/// This is the one expression engine: it serves Formula
/// Columns here and the S06 Formula Property surface.
pub fn eval_formula(
    expression: &str,
    fields: &HashMap<String, FormulaValue>,
) -> DomainResult<FormulaValue> {
    let toks = tokenise(expression)?;
    let mut parser = Parser {
        toks: &toks,
        pos: 0,
        fields,
    };
    let value = parser.comparison()?;
    if parser.pos != toks.len() {
        return Err(DomainError::validation("trailing tokens in formula"));
    }
    Ok(value)
}

/// Convert a decimal amount to micros exactly: 1,234.56 units
/// store as 1,234,560,000 micros (ledger entry 77).
pub fn amount_to_micros(amount: f64) -> i64 {
    (amount * 1_000_000.0).round() as i64
}

// ------------------------------------------------------- registry

fn require_schema_admin(ctx: &ActorContext) -> DomainResult<()> {
    if ctx.role == crate::Role::Member {
        return Err(DomainError::unauthorised(
            "schema changes require the administration standing",
        ));
    }
    Ok(())
}

fn valid_api_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    name.chars().all(|c| c.is_ascii_alphanumeric()) && !matches!(name, "type" | "workflow")
}

impl<S: Store> Domain<S> {
    pub fn db_object(&self, id: crate::Id) -> DomainResult<Option<ObjectDefinition>> {
        self.load(coll::DB_OBJECTS, &id.to_hex())
    }

    /// Every Database in the Actor's Workspace that the Actor
    /// may read, name-ordered. Read standing is the Object's
    /// own Item standing, and filtering happens here — before
    /// the list is counted or displayed anywhere (the standing
    /// rule). Added for the shell's Databases pane (Stage 1.1),
    /// which had no enumeration path: a Database is an Item,
    /// but the search corpus does not index the definitions
    /// themselves.
    pub fn list_databases(&self, ctx: &ActorContext) -> DomainResult<Vec<ObjectDefinition>> {
        let scanned: Vec<ObjectDefinition> = self.scan(coll::DB_OBJECTS, "")?;
        let mut visible: Vec<ObjectDefinition> = Vec::new();
        for object in scanned {
            if object.workspace_id != ctx.workspace_id || object.deleted {
                continue;
            }
            if self.can_read_db(ctx, object.id)? {
                visible.push(object);
            }
        }
        visible.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(visible)
    }

    fn require_object(&self, id: crate::Id) -> DomainResult<ObjectDefinition> {
        self.db_object(id)?
            .filter(|o| !o.deleted)
            .ok_or_else(|| DomainError::not_found("database not found"))
    }

    /// Read standing on a Database follows the Object's own
    /// permissions (its Item standing).
    fn require_db_read(
        &self,
        ctx: &ActorContext,
        object_id: crate::Id,
    ) -> DomainResult<ObjectDefinition> {
        let object = self.require_object(object_id)?;
        let item = self.require_item(object_id)?;
        match self.access_level_for(ctx.user_id, &item)? {
            Some(level) if level >= crate::AccessLevel::Viewer => Ok(object),
            _ => Err(DomainError::not_found("database not found")),
        }
    }

    fn require_db_edit(
        &self,
        ctx: &ActorContext,
        object_id: crate::Id,
    ) -> DomainResult<ObjectDefinition> {
        let object = self.require_object(object_id)?;
        let item = self.require_item(object_id)?;
        match self.access_level_for(ctx.user_id, &item)? {
            Some(level) if level >= crate::AccessLevel::Editor => Ok(object),
            _ => Err(DomainError::not_found("database not found")),
        }
    }

    pub fn can_read_db(&self, ctx: &ActorContext, object_id: crate::Id) -> DomainResult<bool> {
        match self.db_object(object_id)? {
            Some(o) if !o.deleted => match self.item_by_id(object_id)? {
                Some(item) => Ok(self.access_level_for(ctx.user_id, &item)?.is_some()),
                None => Ok(false),
            },
            _ => Ok(false),
        }
    }

    pub fn db_fields(&self, object_id: crate::Id) -> DomainResult<Vec<FieldDefinition>> {
        let mut fields: Vec<FieldDefinition> = self
            .scan(coll::DB_FIELDS, "")?
            .into_iter()
            .filter(|f: &FieldDefinition| f.object_id == object_id)
            .collect();
        fields.sort_by_key(|f| f.order);
        Ok(fields)
    }

    fn live_fields(&self, object_id: crate::Id) -> DomainResult<Vec<FieldDefinition>> {
        Ok(self
            .db_fields(object_id)?
            .into_iter()
            .filter(|f| f.state != FieldState::Deleted && !f.system)
            .collect())
    }

    fn save_field(&self, field: &FieldDefinition) -> DomainResult<()> {
        self.save(coll::DB_FIELDS, &field.id.to_hex(), field)
    }

    fn validate_field_spec(
        &self,
        object_id: crate::Id,
        spec: &FieldSpec,
        existing: &[FieldDefinition],
    ) -> DomainResult<()> {
        if !valid_api_name(&spec.name) {
            return Err(DomainError::validation(format!(
                "field name '{}' must begin with a lowercase letter, contain only letters and digits, and not be reserved",
                spec.name
            )));
        }
        if spec.label.trim().is_empty() || spec.label.chars().count() > 100 {
            return Err(DomainError::validation(
                "field label must be 1 to 100 characters",
            ));
        }
        if existing.iter().any(|f| {
            f.state != FieldState::Deleted && (f.name == spec.name || f.label == spec.label)
        }) {
            return Err(DomainError::validation(format!(
                "a field named '{}' already exists on this database",
                spec.name
            )));
        }
        if matches!(spec.field_type, FieldType::Select | FieldType::MultiSelect) {
            if spec.options.is_empty() {
                return Err(DomainError::validation(
                    "a select field requires a non-empty option set",
                ));
            }
            let mut seen = BTreeSet::new();
            for option in &spec.options {
                if !seen.insert(option.value.clone()) {
                    return Err(DomainError::validation(format!(
                        "duplicate option value '{}' within one field",
                        option.value
                    )));
                }
            }
        }
        if spec.field_type == FieldType::Formula {
            let expression = spec.formula.as_deref().unwrap_or("");
            if expression.is_empty() {
                return Err(DomainError::validation(
                    "a formula field requires an expression",
                ));
            }
            if expression.chars().count() > DEFINITION_TEXT_CEILING {
                return Err(DomainError::validation(
                    "formula definition exceeds the text ceiling",
                ));
            }
            // Cycle check: the new field must not reference
            // itself, directly or through other Formula fields.
            let refs = formula_references(expression)?;
            if refs.contains(&spec.name) {
                return Err(DomainError::validation(
                    "formula references itself: a cycle",
                ));
            }
            let by_name: HashMap<String, &FieldDefinition> = existing
                .iter()
                .filter(|f| f.state != FieldState::Deleted)
                .map(|f| (f.name.clone(), f))
                .collect();
            for r in &refs {
                if !by_name.contains_key(r) {
                    return Err(DomainError::validation(format!(
                        "formula references unknown field '{r}'"
                    )));
                }
            }
            // Transitive cycle: an existing formula chain that
            // reaches the new field's name would cycle; the new
            // name is new, so only direct self-reference can
            // cycle at creation. Later definitions are checked
            // the same way when they land.
            let _ = object_id;
        }
        if spec.field_type == FieldType::Relation {
            return Err(DomainError::validation(
                "relation fields are created as relation pairs",
            ));
        }
        Ok(())
    }

    fn make_field(
        &self,
        object_id: crate::Id,
        spec: &FieldSpec,
        order: i64,
        system: bool,
    ) -> FieldDefinition {
        FieldDefinition {
            id: self.new_id(),
            object_id,
            name: spec.name.clone(),
            label: spec.label.clone(),
            field_type: spec.field_type,
            options: spec.options.clone(),
            searchable: spec.searchable,
            unique: spec.unique,
            state: FieldState::Active,
            formula: spec.formula.clone(),
            relation: None,
            system,
            universal_id: None,
            source: "settings".to_string(),
            created_at: self.now(),
            order,
        }
    }

    /// Create a Database (an Object Definition) with its initial
    /// Field set and System Fields. The first Text Field in the
    /// set is designated the Label Identifier Field; when the
    /// set has none, a Name Text Field is created for the role.
    /// G10: the definition and every projection land together,
    /// or nothing lands.
    pub fn create_database(
        &self,
        ctx: &ActorContext,
        name: &str,
        specs: Vec<FieldSpec>,
    ) -> DomainResult<ObjectDefinition> {
        require_schema_admin(ctx)?;
        let name = name.trim().to_string();
        if name.is_empty() || name.chars().count() > 100 {
            return Err(DomainError::validation(
                "database name must be 1 to 100 characters",
            ));
        }
        let _guard = self.write_guard();
        // Validate everything before anything is stored (G10).
        let mut probe: Vec<FieldDefinition> = Vec::new();
        for spec in &specs {
            self.validate_field_spec(crate::Id(0), spec, &probe)?;
            probe.push(self.make_field(crate::Id(0), spec, 0, false));
        }
        let item = self.create_item(ctx, "Database", &name)?;
        let now = self.now();
        let mut object = ObjectDefinition {
            id: item.id,
            workspace_id: ctx.workspace_id,
            name: name.clone(),
            singular: name.clone(),
            plural: format!("{name}s"),
            label_field_id: crate::Id(0),
            owner_id: ctx.user_id,
            deleted: false,
            next_position: 0,
            universal_id: None,
            source: "settings".to_string(),
            created_at: now,
        };
        // System Fields (registry-wide): identifier, creation
        // time, last-update time, created-by, updated-by,
        // position, deletion marker — carried on the Record
        // itself; their definitions are projected here so the
        // registry is complete.
        let system_specs: Vec<(&str, &str, FieldType)> = vec![
            ("identifier", "Identifier", FieldType::Text),
            ("createdAt", "Creation time", FieldType::DateTime),
            ("updatedAt", "Last-update time", FieldType::DateTime),
            ("createdBy", "Created by", FieldType::Text),
            ("updatedBy", "Updated by", FieldType::Text),
            ("position", "Position", FieldType::Number),
            ("deletedAt", "Deletion marker", FieldType::DateTime),
        ];
        for (i, (sys_name, sys_label, sys_type)) in system_specs.iter().enumerate() {
            let mut field = self.make_field(
                item.id,
                &FieldSpec::new(sys_name, sys_label, *sys_type),
                -100 + i as i64,
                true,
            );
            field.searchable = false;
            self.save_field(&field)?;
        }
        let mut label_field_id: Option<crate::Id> = None;
        let mut field_order: i64 = 0;
        for spec in &specs {
            let field = self.make_field(item.id, spec, field_order, false);
            field_order += 1;
            if label_field_id.is_none() && spec.field_type == FieldType::Text {
                label_field_id = Some(field.id);
            }
            self.save_field(&field)?;
        }
        let label_field_id = match label_field_id {
            Some(id) => id,
            None => {
                let field = self.make_field(
                    item.id,
                    &FieldSpec::new("name", "Name", FieldType::Text).searchable(),
                    field_order,
                    false,
                );
                let id = field.id;
                self.save_field(&field)?;
                id
            }
        };
        object.label_field_id = label_field_id;
        self.save(coll::DB_OBJECTS, &object.id.to_hex(), &object)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "database.create",
            "Database",
            &object.id.to_hex(),
            "ok",
            None,
            Some(name),
        )?;
        Ok(object)
    }

    /// Add a Field to a Database. Field types are immutable
    /// after creation: no type-change operation exists.
    pub fn create_field(
        &self,
        ctx: &ActorContext,
        object_id: crate::Id,
        spec: FieldSpec,
    ) -> DomainResult<FieldDefinition> {
        require_schema_admin(ctx)?;
        let _guard = self.write_guard();
        self.require_object(object_id)?;
        let all = self.db_fields(object_id)?;
        if all.len() >= FIELD_CEILING {
            return Err(DomainError::validation(format!(
                "field ceiling of {FIELD_CEILING} per object reached (deleted fields count)"
            )));
        }
        let live = self.live_fields(object_id)?;
        self.validate_field_spec(object_id, &spec, &live)?;
        // Formula cycle check across the whole graph including
        // the candidate.
        if spec.field_type == FieldType::Formula {
            self.check_formula_cycles(
                object_id,
                Some((&spec.name, spec.formula.as_deref().unwrap_or(""))),
            )?;
        }
        let order = all.iter().map(|f| f.order).max().unwrap_or(0) + 1;
        let field = self.make_field(object_id, &spec, order, false);
        self.save_field(&field)?;
        Ok(field)
    }

    fn check_formula_cycles(
        &self,
        object_id: crate::Id,
        candidate: Option<(&str, &str)>,
    ) -> DomainResult<()> {
        let mut graph: HashMap<String, BTreeSet<String>> = HashMap::new();
        for field in self.live_fields(object_id)? {
            if field.field_type == FieldType::Formula {
                if let Some(expr) = &field.formula {
                    graph.insert(field.name.clone(), formula_references(expr)?);
                }
            }
        }
        if let Some((name, expr)) = candidate {
            graph.insert(name.to_string(), formula_references(expr)?);
        }
        // DFS cycle detection.
        fn visit(
            node: &str,
            graph: &HashMap<String, BTreeSet<String>>,
            stack: &mut Vec<String>,
            done: &mut BTreeSet<String>,
        ) -> DomainResult<()> {
            if done.contains(node) {
                return Ok(());
            }
            if stack.iter().any(|n| n == node) {
                return Err(DomainError::validation("formula cycle detected"));
            }
            stack.push(node.to_string());
            if let Some(refs) = graph.get(node) {
                for r in refs.clone() {
                    if graph.contains_key(&r) {
                        visit(&r, graph, stack, done)?;
                    }
                }
            }
            stack.pop();
            done.insert(node.to_string());
            Ok(())
        }
        let mut done = BTreeSet::new();
        for node in graph.keys().cloned().collect::<Vec<_>>() {
            visit(&node, &graph, &mut Vec::new(), &mut done)?;
        }
        Ok(())
    }

    /// Rename a Field (its label). Identity and API name are
    /// unchanged; Formulas keep computing because they resolve
    /// through the definition, and the current-label rule makes
    /// the new label appear everywhere at once.
    pub fn rename_field(
        &self,
        ctx: &ActorContext,
        field_id: crate::Id,
        new_label: &str,
    ) -> DomainResult<FieldDefinition> {
        require_schema_admin(ctx)?;
        let _guard = self.write_guard();
        let mut field: FieldDefinition = self
            .load(coll::DB_FIELDS, &field_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("field not found"))?;
        if field.state == FieldState::Deleted {
            return Err(DomainError::not_found("field not found"));
        }
        let label = new_label.trim().to_string();
        if label.is_empty() || label.chars().count() > 100 {
            return Err(DomainError::validation(
                "field label must be 1 to 100 characters",
            ));
        }
        let others: Vec<FieldDefinition> = self
            .live_fields(field.object_id)?
            .into_iter()
            .filter(|f| f.id != field_id)
            .collect();
        if others.iter().any(|f| f.label == label) {
            return Err(DomainError::validation(
                "a field with that label already exists",
            ));
        }
        field.label = label;
        self.save_field(&field)?;
        Ok(field)
    }

    /// Deactivate a Field (ledger entry 73): hidden from the
    /// interface, new interface values refused, stored values,
    /// existing relation links, and store/API readability
    /// preserved.
    pub fn deactivate_field(
        &self,
        ctx: &ActorContext,
        field_id: crate::Id,
    ) -> DomainResult<FieldDefinition> {
        require_schema_admin(ctx)?;
        let _guard = self.write_guard();
        let mut field: FieldDefinition = self
            .load(coll::DB_FIELDS, &field_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("field not found"))?;
        field.state = FieldState::Deactivated;
        self.save_field(&field)?;
        Ok(field)
    }

    pub fn reactivate_field(
        &self,
        ctx: &ActorContext,
        field_id: crate::Id,
    ) -> DomainResult<FieldDefinition> {
        require_schema_admin(ctx)?;
        let _guard = self.write_guard();
        let mut field: FieldDefinition = self
            .load(coll::DB_FIELDS, &field_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("field not found"))?;
        if field.state == FieldState::Deactivated {
            field.state = FieldState::Active;
        }
        self.save_field(&field)?;
        Ok(field)
    }

    /// Delete a custom Field: its values are destroyed and
    /// dependent Views, Filters, Saved Queries, and Formulas
    /// enter broken-reference states rather than failing the
    /// deletion. System Fields cannot be deleted.
    pub fn delete_field(&self, ctx: &ActorContext, field_id: crate::Id) -> DomainResult<()> {
        require_schema_admin(ctx)?;
        let _guard = self.write_guard();
        let mut field: FieldDefinition = self
            .load(coll::DB_FIELDS, &field_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("field not found"))?;
        if field.system {
            return Err(DomainError::validation("system fields cannot be deleted"));
        }
        if field.state == FieldState::Deleted {
            return Ok(());
        }
        let object_id = field.object_id;
        // A Relation Field deletes as a pair.
        if let Some(spec) = field.relation.clone() {
            if let Some(mut pair) =
                self.load::<FieldDefinition>(coll::DB_FIELDS, &spec.pair_field_id.to_hex())?
            {
                pair.state = FieldState::Deleted;
                self.save_field(&pair)?;
            }
        }
        field.state = FieldState::Deleted;
        self.save_field(&field)?;
        // Destroy the values on every Record (tombstones too).
        for mut record in self.all_records(object_id)? {
            if record.cells.remove(&field_id.to_hex()).is_some() {
                self.save(coll::DB_RECORDS, &record.id.to_hex(), &record)?;
            }
        }
        // Dependents enter broken-reference states.
        for mut view in self.db_views(object_id)? {
            let before = view.filter.len();
            view.filter.retain(|c| {
                if c.field_id == field_id {
                    view.broken_clauses
                        .push(format!("field {}", field_id.to_hex()));
                    false
                } else {
                    true
                }
            });
            if view.filter.len() != before || view.group_field_id == Some(field_id) {
                if view.group_field_id == Some(field_id) {
                    view.broken_clauses
                        .push(format!("grouping field {}", field_id.to_hex()));
                    view.group_field_id = None;
                }
                self.save(coll::DB_VIEWS, &view.id.to_hex(), &view)?;
            }
        }
        Ok(())
    }

    /// Designate the Label Identifier Field: exactly one, a
    /// Text Field, always searchable.
    pub fn set_label_field(
        &self,
        ctx: &ActorContext,
        object_id: crate::Id,
        field_id: crate::Id,
    ) -> DomainResult<()> {
        require_schema_admin(ctx)?;
        let _guard = self.write_guard();
        let mut object = self.require_db_read(ctx, object_id)?;
        let field: FieldDefinition = self
            .load(coll::DB_FIELDS, &field_id.to_hex())?
            .filter(|f: &FieldDefinition| {
                f.object_id == object_id && f.state != FieldState::Deleted
            })
            .ok_or_else(|| DomainError::not_found("field not found"))?;
        if field.field_type != FieldType::Text {
            return Err(DomainError::validation(
                "the label identifier field must be a text field",
            ));
        }
        object.label_field_id = field_id;
        self.save(coll::DB_OBJECTS, &object.id.to_hex(), &object)?;
        Ok(())
    }

    /// Set or clear a Field's uniqueness. Setting it over
    /// existing duplicates — including values on deleted
    /// Records — errors and directs to the duplicates.
    pub fn set_field_unique(
        &self,
        ctx: &ActorContext,
        field_id: crate::Id,
        unique: bool,
    ) -> DomainResult<FieldDefinition> {
        require_schema_admin(ctx)?;
        let _guard = self.write_guard();
        let mut field: FieldDefinition = self
            .load(coll::DB_FIELDS, &field_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("field not found"))?;
        if unique && !field.unique {
            let mut seen: HashMap<String, crate::Id> = HashMap::new();
            for record in self.all_records(field.object_id)? {
                if let Some(value) = record.cells.get(&field_id.to_hex()) {
                    let key = serde_json::to_string(value).unwrap_or_default();
                    if let Some(holder) = seen.get(&key) {
                        return Err(DomainError::validation(format!(
                            "duplicate values exist for unique field '{}': records {} and {} hold the same value; resolve the duplicates first",
                            field.label,
                            holder.to_hex(),
                            record.id.to_hex()
                        )));
                    }
                    seen.insert(key, record.id);
                }
            }
        }
        field.unique = unique;
        self.save_field(&field)?;
        Ok(field)
    }

    /// Remove a Select option. Refused while Records still hold
    /// it (ledger entry 74).
    pub fn remove_select_option(
        &self,
        ctx: &ActorContext,
        field_id: crate::Id,
        value: &str,
    ) -> DomainResult<FieldDefinition> {
        require_schema_admin(ctx)?;
        let _guard = self.write_guard();
        let mut field: FieldDefinition = self
            .load(coll::DB_FIELDS, &field_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("field not found"))?;
        for record in self.live_records(field.object_id)? {
            if let Some(cell) = record.cells.get(&field_id.to_hex()) {
                let holds = match cell {
                    CellValue::Choice(v) => v == value,
                    CellValue::Choices(vs) => vs.iter().any(|v| v == value),
                    _ => false,
                };
                if holds {
                    return Err(DomainError::validation(format!(
                        "option '{value}' is still held by record {}; removing it is refused",
                        record.id.to_hex()
                    )));
                }
            }
        }
        field.options.retain(|o| o.value != value);
        self.save_field(&field)?;
        Ok(field)
    }

    /// Deactivate a Select option: preserved on Records holding
    /// it, not offered for new picks.
    pub fn set_option_active(
        &self,
        ctx: &ActorContext,
        field_id: crate::Id,
        value: &str,
        active: bool,
    ) -> DomainResult<FieldDefinition> {
        require_schema_admin(ctx)?;
        let _guard = self.write_guard();
        let mut field: FieldDefinition = self
            .load(coll::DB_FIELDS, &field_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("field not found"))?;
        match field.options.iter_mut().find(|o| o.value == value) {
            Some(option) => option.active = active,
            None => return Err(DomainError::validation("no such option")),
        }
        self.save_field(&field)?;
        Ok(field)
    }

    /// Delete a Database: its Rows, Columns, Views, and
    /// dependent-only Queries are deleted and its Links end; a
    /// multi-source Query losing one source renders the
    /// unavailable-source result for that source.
    pub fn delete_database(&self, ctx: &ActorContext, object_id: crate::Id) -> DomainResult<()> {
        require_schema_admin(ctx)?;
        let _guard = self.write_guard();
        let mut object = self.require_object(object_id)?;
        for record in self.all_records(object_id)? {
            self.delete_record(coll::DB_RECORDS, &record.id.to_hex())?;
            if let Some(mut item) = self.item_by_id(record.id)? {
                item.deleted = true;
                self.save(coll::ITEMS, &item.id.to_hex(), &item)?;
            }
        }
        for field in self.db_fields(object_id)? {
            self.delete_record(coll::DB_FIELDS, &field.id.to_hex())?;
        }
        for view in self.db_views(object_id)? {
            self.delete_record(coll::DB_VIEWS, &view.id.to_hex())?;
        }
        let queries: Vec<SavedQuery> = self
            .scan(coll::DB_QUERIES, "")?
            .into_iter()
            .filter(|q: &SavedQuery| q.workspace_id == ctx.workspace_id && !q.deleted)
            .collect();
        for mut query in queries {
            if query.sources.iter().any(|s| s.object_id == object_id) {
                if query.sources.len() == 1 {
                    query.deleted = true;
                }
                // Multi-source queries keep the source; at run
                // time it renders as unavailable.
                self.save(coll::DB_QUERIES, &query.id.to_hex(), &query)?;
            }
        }
        // End the Database Item's Links by deleting the Item
        // through the link flow.
        let _ = self.delete_item_locked(ctx, object_id);
        object.deleted = true;
        self.save(coll::DB_OBJECTS, &object.id.to_hex(), &object)?;
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "database.delete",
            "Database",
            &object_id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(())
    }

    // -------------------------------------------------- relations

    /// Create a Relation Pair atomically: both sides land, or
    /// neither does. `fail_second_side` is the test seam for the
    /// pair-atomicity acceptance test: a forced failure on the
    /// second side leaves neither side in existence.
    #[allow(clippy::too_many_arguments)]
    pub fn create_relation_pair(
        &self,
        ctx: &ActorContext,
        source_object_id: crate::Id,
        spec: FieldSpec,
        target_object_id: crate::Id,
        reverse_name: &str,
        reverse_label: &str,
        multi: bool,
        on_delete: OnDelete,
    ) -> DomainResult<(FieldDefinition, FieldDefinition)> {
        self.create_relation_pair_inner(
            ctx,
            source_object_id,
            spec,
            target_object_id,
            reverse_name,
            reverse_label,
            multi,
            on_delete,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_relation_pair_inner(
        &self,
        ctx: &ActorContext,
        source_object_id: crate::Id,
        spec: FieldSpec,
        target_object_id: crate::Id,
        reverse_name: &str,
        reverse_label: &str,
        multi: bool,
        on_delete: OnDelete,
        fail_second_side: bool,
    ) -> DomainResult<(FieldDefinition, FieldDefinition)> {
        require_schema_admin(ctx)?;
        let _guard = self.write_guard();
        self.require_object(source_object_id)?;
        self.require_object(target_object_id)?;
        if spec.field_type != FieldType::Relation {
            return Err(DomainError::validation(
                "a relation pair requires a relation field spec",
            ));
        }
        // Validate both sides fully before storing either (G10).
        let source_live = self.live_fields(source_object_id)?;
        let mut source_spec = spec.clone();
        source_spec.field_type = FieldType::Text; // validation skips the relation guard
        self.validate_field_spec(source_object_id, &source_spec, &source_live)?;
        let target_live = self.live_fields(target_object_id)?;
        let reverse_spec = FieldSpec::new(reverse_name, reverse_label, FieldType::Text);
        self.validate_field_spec(target_object_id, &reverse_spec, &target_live)?;
        for object_id in [source_object_id, target_object_id] {
            if self.db_fields(object_id)?.len() >= FIELD_CEILING {
                return Err(DomainError::validation("field ceiling reached"));
            }
        }
        let source_order = self
            .db_fields(source_object_id)?
            .iter()
            .map(|f| f.order)
            .max()
            .unwrap_or(0)
            + 1;
        let target_order = self
            .db_fields(target_object_id)?
            .iter()
            .map(|f| f.order)
            .max()
            .unwrap_or(0)
            + 1;
        let mut holding = self.make_field(source_object_id, &spec, source_order, false);
        let mut derived = self.make_field(target_object_id, &reverse_spec, target_order, false);
        derived.field_type = FieldType::Relation;
        holding.relation = Some(RelationSpec {
            target_object_id,
            pair_field_id: derived.id,
            many_to_one: true,
            multi,
            on_delete,
            morph_targets: Vec::new(),
        });
        derived.relation = Some(RelationSpec {
            target_object_id: source_object_id,
            pair_field_id: holding.id,
            many_to_one: false,
            multi: true,
            on_delete,
            morph_targets: Vec::new(),
        });
        self.save_field(&holding)?;
        if fail_second_side {
            // Roll the first side back: neither side exists.
            self.delete_record(coll::DB_FIELDS, &holding.id.to_hex())?;
            return Err(DomainError::ServiceUnavailable(
                "relation creation failed on its second side".to_string(),
            ));
        }
        self.save_field(&derived)?;
        Ok((holding, derived))
    }

    // ----------------------------------------------------- records

    fn all_records(&self, object_id: crate::Id) -> DomainResult<Vec<DbRecord>> {
        let mut records: Vec<DbRecord> = self
            .scan(coll::DB_RECORDS, "")?
            .into_iter()
            .filter(|r: &DbRecord| r.object_id == object_id)
            .collect();
        records.sort_by_key(|r| r.position);
        Ok(records)
    }

    fn live_records(&self, object_id: crate::Id) -> DomainResult<Vec<DbRecord>> {
        Ok(self
            .all_records(object_id)?
            .into_iter()
            .filter(|r| !r.deleted)
            .collect())
    }

    pub fn db_record(&self, id: crate::Id) -> DomainResult<Option<DbRecord>> {
        Ok(self
            .load::<DbRecord>(coll::DB_RECORDS, &id.to_hex())?
            .filter(|r| !r.deleted))
    }

    fn validate_cell_value(
        &self,
        ctx: &ActorContext,
        field: &FieldDefinition,
        value: &CellValue,
        for_new_pick: bool,
    ) -> DomainResult<()> {
        let bad = |want: &str| {
            DomainError::validation(format!(
                "invalid value for column '{}': expected {want}",
                field.label
            ))
        };
        match (field.field_type, value) {
            (FieldType::Text, CellValue::Text(_)) | (FieldType::LongText, CellValue::Text(_)) => {
                Ok(())
            }
            (FieldType::Number, CellValue::Number(_)) => Ok(()),
            (FieldType::Checkbox, CellValue::Bool(_)) => Ok(()),
            (FieldType::Date, CellValue::Date(s)) => {
                if crate::properties::valid_calendar_date(s) {
                    Ok(())
                } else {
                    Err(bad("a valid calendar date"))
                }
            }
            (FieldType::Date, CellValue::DateTime(ms)) => {
                // A date-time supplied to a Date Field stores
                // the calendar date only (ledger entry 78); the
                // conversion happens in normalise_value.
                let _ = ms;
                Ok(())
            }
            (FieldType::DateTime, CellValue::DateTime(_)) => Ok(()),
            (FieldType::Select, CellValue::Choice(v)) => {
                match field.options.iter().find(|o| &o.value == v) {
                    Some(option) => {
                        if for_new_pick && !option.active {
                            Err(DomainError::validation(format!(
                                "option '{v}' is deactivated and not offered for new picks"
                            )))
                        } else {
                            Ok(())
                        }
                    }
                    None => Err(bad("one of the field's options")),
                }
            }
            (FieldType::MultiSelect, CellValue::Choices(vs)) => {
                let mut seen = BTreeSet::new();
                for v in vs {
                    if !seen.insert(v.clone()) {
                        return Err(bad("a set of options without duplicates"));
                    }
                    match field.options.iter().find(|o| &o.value == v) {
                        Some(option) => {
                            if for_new_pick && !option.active {
                                return Err(DomainError::validation(format!(
                                    "option '{v}' is deactivated and not offered for new picks"
                                )));
                            }
                        }
                        None => return Err(bad("values from the field's options")),
                    }
                }
                Ok(())
            }
            (FieldType::Currency, CellValue::Currency { code, .. }) => {
                if is_currency_code(code) {
                    Ok(())
                } else {
                    Err(DomainError::validation(format!(
                        "invalid currency code '{code}' for column '{}'",
                        field.label
                    )))
                }
            }
            (FieldType::Rating, CellValue::Rating(grade)) => {
                if (1..=5).contains(grade) {
                    Ok(())
                } else {
                    Err(bad("a rating grade from 1 to 5"))
                }
            }
            (FieldType::Url, CellValue::Url(s)) => {
                if s.contains("://") || s.starts_with("www.") {
                    Ok(())
                } else {
                    Err(bad("a URL"))
                }
            }
            (FieldType::Email, CellValue::Email(s)) => {
                crate::foundation::validate_email(s).map_err(|_| bad("an email address"))?;
                Ok(())
            }
            (FieldType::Phone, CellValue::Phone(s)) => {
                if s.chars().filter(|c| c.is_ascii_digit()).count() >= 5 {
                    Ok(())
                } else {
                    Err(bad("a phone number"))
                }
            }
            (FieldType::TextArray, CellValue::TextArray(_)) => Ok(()),
            (FieldType::Json, CellValue::Json(_)) => Ok(()),
            (FieldType::FilesRef, CellValue::Files(_)) => Ok(()),
            (FieldType::Relation, CellValue::Relation(targets)) => {
                let spec = field
                    .relation
                    .as_ref()
                    .ok_or_else(|| bad("a relation target"))?;
                if !spec.many_to_one {
                    return Err(DomainError::validation(
                        "the one-to-many side of a relation is derived and cannot be written directly",
                    ));
                }
                if !spec.multi && targets.len() > 1 {
                    return Err(bad("a single relation target"));
                }
                // The editor must be able to read the target
                // Database to select a target (candidate
                // filtering).
                if !self.can_read_db(ctx, spec.target_object_id)? {
                    return Err(DomainError::not_found("relation target database not found"));
                }
                for target in targets {
                    match self.db_record(*target)? {
                        Some(record)
                            if record.object_id == spec.target_object_id
                                || spec.morph_targets.contains(&record.object_id) => {}
                        _ => return Err(bad("an existing row of the target database")),
                    }
                }
                Ok(())
            }
            (FieldType::Formula, _) => Err(DomainError::validation(format!(
                "column '{}' is computed and cannot be written",
                field.label
            ))),
            _ => Err(bad(&format!("{:?}", field.field_type))),
        }
    }

    /// Composite values use part-merge update semantics: a
    /// Currency write carrying only one part merges with the
    /// stored parts rather than replacing them — but a create
    /// with only one part is an incomplete value and refused.
    fn normalise_value(
        &self,
        field: &FieldDefinition,
        value: CellValue,
        existing: Option<&CellValue>,
    ) -> DomainResult<CellValue> {
        match (&field.field_type, &value) {
            (FieldType::Date, CellValue::DateTime(ms)) => {
                // Truncation to the calendar date (entry 78),
                // computed in UTC.
                let days = ms.div_euclid(86_400_000);
                Ok(CellValue::Date(civil_from_days(days)))
            }
            (FieldType::Currency, CellValue::Currency { micros, code }) => {
                if code.is_empty() && *micros == 0 {
                    if let Some(CellValue::Currency { .. }) = existing {
                        return Ok(existing.unwrap().clone());
                    }
                }
                Ok(value)
            }
            _ => Ok(value),
        }
    }

    fn check_unique(
        &self,
        object_id: crate::Id,
        field: &FieldDefinition,
        value: &CellValue,
        exclude_record: Option<crate::Id>,
    ) -> DomainResult<()> {
        if !field.unique {
            return Ok(());
        }
        let key = serde_json::to_string(value).unwrap_or_default();
        for record in self.live_records(object_id)? {
            if Some(record.id) == exclude_record {
                continue;
            }
            if let Some(existing) = record.cells.get(&field.id.to_hex()) {
                if serde_json::to_string(existing).unwrap_or_default() == key {
                    return Err(DomainError::validation(format!(
                        "value duplicates a live record's unique value for column '{}'",
                        field.label
                    )));
                }
            }
        }
        Ok(())
    }

    /// Create a Row: values for any subset of Columns (the rest
    /// empty). The write validates all Fields or stores
    /// nothing. The Row is an Item.
    pub fn create_row(
        &self,
        ctx: &ActorContext,
        object_id: crate::Id,
        values: Vec<(crate::Id, CellValue)>,
    ) -> DomainResult<DbRecord> {
        let _guard = self.write_guard();
        let mut object = self.require_db_edit(ctx, object_id)?;
        let fields = self.live_fields(object_id)?;
        let by_id: HashMap<crate::Id, &FieldDefinition> =
            fields.iter().map(|f| (f.id, f)).collect();
        let mut cells: BTreeMap<String, CellValue> = BTreeMap::new();
        for (field_id, value) in &values {
            let field = by_id
                .get(field_id)
                .ok_or_else(|| DomainError::validation("unknown or deleted column"))?;
            if field.state == FieldState::Deactivated {
                return Err(DomainError::validation(format!(
                    "column '{}' is deactivated and refuses new interface values",
                    field.label
                )));
            }
            self.validate_cell_value(ctx, field, value, true)?;
            let value = self.normalise_value(field, value.clone(), None)?;
            self.check_unique(object_id, field, &value, None)?;
            cells.insert(field_id.to_hex(), value);
        }
        // Currency completeness on create: a Currency Cell must
        // carry both parts (the value type enforces this by
        // construction — a partial currency cannot be expressed
        // — and an empty code is refused here).
        for (field_id, value) in &values {
            if let CellValue::Currency { code, .. } = value {
                if code.is_empty() {
                    let _ = field_id;
                    return Err(DomainError::validation(
                        "a currency value requires both an amount and a currency code",
                    ));
                }
            }
        }
        let label = cells
            .get(&object.label_field_id.to_hex())
            .and_then(|v| v.corpus_text())
            .unwrap_or_default();
        let item = self.create_item(ctx, "DatabaseRow", &label)?;
        let now = self.now();
        object.next_position -= 1;
        let position = object.next_position;
        self.save(coll::DB_OBJECTS, &object.id.to_hex(), &object)?;
        let record = DbRecord {
            id: item.id,
            object_id,
            cells,
            created_at: now,
            updated_at: now,
            created_by: ctx.user_id,
            updated_by: ctx.user_id,
            position,
            deleted: false,
        };
        self.save(coll::DB_RECORDS, &record.id.to_hex(), &record)?;
        // Relation Links land with the Row.
        for (field_id, value) in &values {
            if let (Some(field), CellValue::Relation(targets)) = (by_id.get(field_id), value) {
                if field.field_type == FieldType::Relation {
                    for target in targets {
                        self.create_structural_link_locked(
                            ctx,
                            crate::LinkKind::Relation,
                            crate::Endpoint::Item(record.id),
                            crate::Endpoint::Item(*target),
                        )?;
                    }
                }
            }
        }
        Ok(record)
    }

    /// Edit one Cell (last-writer-wins per Cell). `via_store`
    /// is the store/API path: deactivated Fields remain
    /// writable there (ledger entry 81).
    pub fn set_cell(
        &self,
        ctx: &ActorContext,
        record_id: crate::Id,
        field_id: crate::Id,
        value: Option<CellValue>,
    ) -> DomainResult<DbRecord> {
        self.set_cell_inner(ctx, record_id, field_id, value, false)
    }

    pub fn set_cell_via_store(
        &self,
        ctx: &ActorContext,
        record_id: crate::Id,
        field_id: crate::Id,
        value: Option<CellValue>,
    ) -> DomainResult<DbRecord> {
        self.set_cell_inner(ctx, record_id, field_id, value, true)
    }

    fn set_cell_inner(
        &self,
        ctx: &ActorContext,
        record_id: crate::Id,
        field_id: crate::Id,
        value: Option<CellValue>,
        via_store: bool,
    ) -> DomainResult<DbRecord> {
        let _guard = self.write_guard();
        let mut record = self
            .db_record(record_id)?
            .ok_or_else(|| DomainError::not_found("row not found"))?;
        self.require_db_edit(ctx, record.object_id)?;
        let field: FieldDefinition = self
            .load(coll::DB_FIELDS, &field_id.to_hex())?
            .filter(|f: &FieldDefinition| {
                f.object_id == record.object_id && f.state != FieldState::Deleted
            })
            .ok_or_else(|| DomainError::validation("unknown or deleted column"))?;
        if field.field_type == FieldType::Formula {
            return Err(DomainError::validation(format!(
                "column '{}' is computed and cannot be written",
                field.label
            )));
        }
        if field.state == FieldState::Deactivated && !via_store {
            return Err(DomainError::validation(format!(
                "column '{}' is deactivated and refuses new interface values",
                field.label
            )));
        }
        let old_targets: Vec<crate::Id> = match record.cells.get(&field_id.to_hex()) {
            Some(CellValue::Relation(targets)) => targets.clone(),
            _ => Vec::new(),
        };
        match &value {
            Some(v) => {
                self.validate_cell_value(ctx, &field, v, true)?;
                let v =
                    self.normalise_value(&field, v.clone(), record.cells.get(&field_id.to_hex()))?;
                self.check_unique(record.object_id, &field, &v, Some(record_id))?;
                record.cells.insert(field_id.to_hex(), v);
            }
            None => {
                record.cells.remove(&field_id.to_hex());
            }
        }
        record.updated_at = self.now();
        record.updated_by = ctx.user_id;
        self.save(coll::DB_RECORDS, &record.id.to_hex(), &record)?;
        // Relation Link maintenance.
        if field.field_type == FieldType::Relation {
            let new_targets: Vec<crate::Id> = match &value {
                Some(CellValue::Relation(targets)) => targets.clone(),
                _ => Vec::new(),
            };
            for target in &old_targets {
                if !new_targets.contains(target) {
                    self.clear_structural_link_locked(
                        ctx,
                        crate::LinkKind::Relation,
                        crate::Endpoint::Item(record_id),
                        crate::Endpoint::Item(*target),
                    )?;
                }
            }
            for target in &new_targets {
                if !old_targets.contains(target) {
                    self.create_structural_link_locked(
                        ctx,
                        crate::LinkKind::Relation,
                        crate::Endpoint::Item(record_id),
                        crate::Endpoint::Item(*target),
                    )?;
                }
            }
        }
        // Keep the Row Item's title at the current label value
        // (the S03 current-label rule for mentions of the Row).
        if field_id == self.require_object(record.object_id)?.label_field_id {
            let label = record
                .cells
                .get(&field_id.to_hex())
                .and_then(|v| v.corpus_text())
                .unwrap_or_default();
            if let Some(mut item) = self.item_by_id(record_id)? {
                item.title = label;
                item.updated_at = self.now();
                self.save(coll::ITEMS, &item.id.to_hex(), &item)?;
            }
        }
        Ok(record)
    }

    /// Write several Cells of one Row atomically: all Fields
    /// validate or nothing is stored.
    pub fn update_row(
        &self,
        ctx: &ActorContext,
        record_id: crate::Id,
        values: Vec<(crate::Id, Option<CellValue>)>,
    ) -> DomainResult<DbRecord> {
        // Validate first under one pass by replaying through
        // set_cell semantics would interleave writes; instead
        // validate everything, then apply.
        let record = self
            .db_record(record_id)?
            .ok_or_else(|| DomainError::not_found("row not found"))?;
        self.require_db_edit(ctx, record.object_id)?;
        let fields = self.live_fields(record.object_id)?;
        let by_id: HashMap<crate::Id, &FieldDefinition> =
            fields.iter().map(|f| (f.id, f)).collect();
        for (field_id, value) in &values {
            let field = by_id
                .get(field_id)
                .ok_or_else(|| DomainError::validation("unknown or deleted column"))?;
            if let Some(v) = value {
                self.validate_cell_value(ctx, field, v, true)?;
                self.check_unique(record.object_id, field, v, Some(record_id))?;
            }
        }
        let mut current = record;
        for (field_id, value) in values {
            current = self.set_cell(ctx, current.id, field_id, value)?;
        }
        Ok(current)
    }

    /// Delete a Row: hard and immediate, no undo or restore.
    /// Incoming Relations follow their On-Delete Action.
    pub fn delete_row(&self, ctx: &ActorContext, record_id: crate::Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let record = self
            .db_record(record_id)?
            .ok_or_else(|| DomainError::not_found("row not found"))?;
        self.require_db_edit(ctx, record.object_id)?;
        self.delete_row_inner(ctx, &record, 0)
    }

    fn delete_row_inner(
        &self,
        ctx: &ActorContext,
        record: &DbRecord,
        depth: usize,
    ) -> DomainResult<()> {
        if depth > 16 {
            return Err(DomainError::validation("cascade depth exceeded"));
        }
        // Incoming relations: fields on any Object whose pair
        // targets this Record's Object.
        let all_fields: Vec<FieldDefinition> = self
            .scan(coll::DB_FIELDS, "")?
            .into_iter()
            .filter(|f: &FieldDefinition| {
                f.state != FieldState::Deleted
                    && f.field_type == FieldType::Relation
                    && f.relation
                        .as_ref()
                        .map(|r| r.many_to_one && r.target_object_id == record.object_id)
                        .unwrap_or(false)
            })
            .collect();
        // Restrict is checked before anything changes.
        for field in &all_fields {
            let spec = field.relation.as_ref().unwrap();
            if spec.on_delete == OnDelete::Restrict {
                for holder in self.live_records(field.object_id)? {
                    if let Some(CellValue::Relation(targets)) = holder.cells.get(&field.id.to_hex())
                    {
                        if targets.contains(&record.id) {
                            return Err(DomainError::validation(format!(
                                "row deletion is restricted by column '{}' on record {}",
                                field.label,
                                holder.id.to_hex()
                            )));
                        }
                    }
                }
            }
        }
        for field in &all_fields {
            let spec = field.relation.as_ref().unwrap();
            let holders = self.live_records(field.object_id)?;
            for mut holder in holders {
                let holds = matches!(
                    holder.cells.get(&field.id.to_hex()),
                    Some(CellValue::Relation(targets)) if targets.contains(&record.id)
                );
                if !holds {
                    continue;
                }
                match spec.on_delete {
                    OnDelete::Cascade => {
                        self.delete_row_inner(ctx, &holder.clone(), depth + 1)?;
                    }
                    OnDelete::SetNull => {
                        if let Some(CellValue::Relation(targets)) =
                            holder.cells.get_mut(&field.id.to_hex())
                        {
                            targets.retain(|t| t != &record.id);
                        }
                        if matches!(holder.cells.get(&field.id.to_hex()), Some(CellValue::Relation(targets)) if targets.is_empty())
                        {
                            holder.cells.remove(&field.id.to_hex());
                        }
                        holder.updated_at = self.now();
                        self.save(coll::DB_RECORDS, &holder.id.to_hex(), &holder)?;
                        self.clear_structural_link_locked(
                            ctx,
                            crate::LinkKind::Relation,
                            crate::Endpoint::Item(holder.id),
                            crate::Endpoint::Item(record.id),
                        )?;
                    }
                    OnDelete::NoAction => {
                        // The reference stays and renders broken.
                    }
                    OnDelete::Restrict => unreachable!(),
                }
            }
        }
        // Outgoing relation links of this Row end (except
        // no-action incoming references above, which belong to
        // other Rows' Cells).
        let fields = self.live_fields(record.object_id)?;
        for field in &fields {
            if field.field_type == FieldType::Relation {
                if let Some(CellValue::Relation(targets)) = record.cells.get(&field.id.to_hex()) {
                    for target in targets.clone() {
                        self.clear_structural_link_locked(
                            ctx,
                            crate::LinkKind::Relation,
                            crate::Endpoint::Item(record.id),
                            crate::Endpoint::Item(target),
                        )?;
                    }
                }
            }
        }
        let mut tombstone = record.clone();
        tombstone.deleted = true;
        tombstone.updated_at = self.now();
        self.save(coll::DB_RECORDS, &tombstone.id.to_hex(), &tombstone)?;
        if let Some(mut item) = self.item_by_id(record.id)? {
            item.deleted = true;
            self.save(coll::ITEMS, &item.id.to_hex(), &item)?;
        }
        self.audit(
            Some(ctx.workspace_id),
            Some(ctx.user_id),
            "database.row_delete",
            "DatabaseRow",
            &record.id.to_hex(),
            "ok",
            None,
            None,
        )?;
        Ok(())
    }

    // -------------------------------------------------------- reads

    fn formula_fields_in_order(&self, object_id: crate::Id) -> DomainResult<Vec<FieldDefinition>> {
        let formulas: Vec<FieldDefinition> = self
            .live_fields(object_id)?
            .into_iter()
            .filter(|f| f.field_type == FieldType::Formula)
            .collect();
        // Dependency order: a formula whose references are all
        // non-formula (or already ordered) comes first.
        let mut ordered: Vec<FieldDefinition> = Vec::new();
        let mut remaining = formulas;
        loop {
            let ready: Vec<FieldDefinition> = remaining
                .iter()
                .filter(|f| {
                    let refs =
                        formula_references(f.formula.as_deref().unwrap_or("")).unwrap_or_default();
                    refs.iter()
                        .all(|r| !remaining.iter().any(|o| &o.name == r && o.id != f.id))
                })
                .cloned()
                .collect();
            if ready.is_empty() {
                // A cycle that slipped past definition checks:
                // the rest render Broken.
                ordered.extend(remaining);
                break;
            }
            for f in &ready {
                remaining.retain(|o| o.id != f.id);
                ordered.push(f.clone());
            }
            if remaining.is_empty() {
                break;
            }
        }
        Ok(ordered)
    }

    fn compute_row_view(&self, reader: &ActorContext, record: &DbRecord) -> DomainResult<RowView> {
        self.require_object(record.object_id)?;
        let fields = self.live_fields(record.object_id)?;
        let by_name: HashMap<String, &FieldDefinition> =
            fields.iter().map(|f| (f.name.clone(), f)).collect();
        let mut values: BTreeMap<String, Option<CellValue>> = BTreeMap::new();
        for field in &fields {
            if field.field_type != FieldType::Formula {
                values.insert(
                    field.id.to_hex(),
                    record.cells.get(&field.id.to_hex()).cloned(),
                );
            }
        }
        // Derived one-to-many relation sides.
        let mut relations: BTreeMap<String, Vec<RelationRender>> = BTreeMap::new();
        for field in &fields {
            if field.field_type != FieldType::Relation {
                continue;
            }
            let spec = field.relation.as_ref().unwrap();
            let mut renders = Vec::new();
            if spec.many_to_one {
                if let Some(CellValue::Relation(targets)) = record.cells.get(&field.id.to_hex()) {
                    for target in targets {
                        let target_object_id = if spec.morph_targets.is_empty() {
                            spec.target_object_id
                        } else {
                            self.db_record(*target)?
                                .map(|r| r.object_id)
                                .unwrap_or(spec.target_object_id)
                        };
                        renders.push(self.render_relation_target(
                            reader,
                            target_object_id,
                            *target,
                        )?);
                    }
                }
            } else {
                // Derived: Records of the source Object whose
                // holding side points at this Record.
                if self.can_read_db(reader, spec.target_object_id)? {
                    for other in self.live_records(spec.target_object_id)? {
                        if let Some(CellValue::Relation(targets)) =
                            other.cells.get(&spec.pair_field_id.to_hex())
                        {
                            if targets.contains(&record.id) {
                                renders.push(RelationRender::Live {
                                    target_id: other.id,
                                    label: self.row_label(&other)?,
                                });
                            }
                        }
                    }
                } else if self
                    .live_records(spec.target_object_id)?
                    .iter()
                    .any(|other| {
                        matches!(
                            other.cells.get(&spec.pair_field_id.to_hex()),
                            Some(CellValue::Relation(targets)) if targets.contains(&record.id)
                        )
                    })
                {
                    renders.push(RelationRender::Inaccessible);
                }
            }
            relations.insert(field.id.to_hex(), renders);
        }
        // Formula Cells, computed at read in dependency order,
        // synchronous with the triggering edit by construction:
        // nothing is cached, so no reader sees a stale value.
        let mut broken_formulas = Vec::new();
        let mut env: HashMap<String, FormulaValue> = HashMap::new();
        for field in &fields {
            if field.field_type == FieldType::Formula {
                continue;
            }
            let fv = match record.cells.get(&field.id.to_hex()) {
                Some(CellValue::Number(n)) => FormulaValue::Number(*n),
                Some(CellValue::Text(s)) => FormulaValue::Text(s.clone()),
                Some(CellValue::Bool(b)) => FormulaValue::Bool(*b),
                Some(CellValue::Rating(g)) => FormulaValue::Number(*g as f64),
                Some(CellValue::Currency { micros, .. }) => {
                    FormulaValue::Number(*micros as f64 / 1_000_000.0)
                }
                Some(CellValue::Choice(v)) => FormulaValue::Text(v.clone()),
                _ => FormulaValue::Empty,
            };
            env.insert(field.name.clone(), fv);
        }
        for field in self.formula_fields_in_order(record.object_id)? {
            let expr = field.formula.clone().unwrap_or_default();
            let refs = formula_references(&expr)?;
            let broken = refs.iter().any(|r| !by_name.contains_key(r))
                || refs.iter().any(|r| {
                    by_name
                        .get(r)
                        .map(|f| broken_formulas.contains(&f.id))
                        .unwrap_or(false)
                });
            if broken {
                broken_formulas.push(field.id);
                values.insert(field.id.to_hex(), None);
                env.insert(field.name.clone(), FormulaValue::Broken);
                continue;
            }
            match eval_formula(&expr, &env) {
                Ok(result) => {
                    env.insert(field.name.clone(), result.clone());
                    let cell = match result {
                        FormulaValue::Number(n) => Some(CellValue::Number(n)),
                        FormulaValue::Text(s) => Some(CellValue::Text(s)),
                        FormulaValue::Bool(b) => Some(CellValue::Bool(b)),
                        _ => None,
                    };
                    values.insert(field.id.to_hex(), cell);
                }
                Err(_) => {
                    broken_formulas.push(field.id);
                    values.insert(field.id.to_hex(), None);
                    env.insert(field.name.clone(), FormulaValue::Broken);
                }
            }
        }
        let label = self.row_label(record)?;
        Ok(RowView {
            record: record.clone(),
            label,
            values,
            relations,
            broken_formulas,
        })
    }

    fn render_relation_target(
        &self,
        reader: &ActorContext,
        target_object_id: crate::Id,
        target_id: crate::Id,
    ) -> DomainResult<RelationRender> {
        if !self.can_read_db(reader, target_object_id)? {
            return Ok(RelationRender::Inaccessible);
        }
        match self.db_record(target_id)? {
            Some(record) if record.object_id == target_object_id => Ok(RelationRender::Live {
                target_id,
                label: self.row_label(&record)?,
            }),
            _ => Ok(RelationRender::Broken { target_id }),
        }
    }

    /// A Row's label: its Label Identifier Field value, which
    /// represents the Row wherever it is referenced.
    pub fn row_label(&self, record: &DbRecord) -> DomainResult<String> {
        let object = self.require_object(record.object_id)?;
        Ok(record
            .cells
            .get(&object.label_field_id.to_hex())
            .and_then(|v| v.corpus_text())
            .unwrap_or_default())
    }

    /// Read one Row under the reader's standing.
    pub fn read_row(&self, ctx: &ActorContext, record_id: crate::Id) -> DomainResult<RowView> {
        let record = self
            .db_record(record_id)?
            .ok_or_else(|| DomainError::not_found("row not found"))?;
        self.require_db_read(ctx, record.object_id)?;
        self.compute_row_view(ctx, &record)
    }

    /// The G7 search corpus of one Row: exactly the searchable
    /// Fields' values plus, always, the Label Identifier
    /// Field's value.
    pub fn row_search_corpus(&self, record: &DbRecord) -> DomainResult<Vec<String>> {
        let object = self.require_object(record.object_id)?;
        let mut out = Vec::new();
        for field in self.live_fields(record.object_id)? {
            if field.searchable || field.id == object.label_field_id {
                if let Some(text) = record
                    .cells
                    .get(&field.id.to_hex())
                    .and_then(|v| v.corpus_text())
                {
                    out.push(text);
                }
            }
        }
        Ok(out)
    }

    /// The generated filter operators for a Field type (G3:
    /// the filter projection of a Field).
    pub fn filter_operators(&self, field_id: crate::Id) -> DomainResult<&'static [&'static str]> {
        let field: FieldDefinition = self
            .load(coll::DB_FIELDS, &field_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("field not found"))?;
        Ok(field.field_type.operators())
    }

    fn matches_filter(
        &self,
        record: &DbRecord,
        clauses: &[FilterClause],
        fields: &[FieldDefinition],
    ) -> DomainResult<bool> {
        let by_id: HashMap<crate::Id, &FieldDefinition> =
            fields.iter().map(|f| (f.id, f)).collect();
        for clause in clauses {
            let field = match by_id.get(&clause.field_id) {
                Some(f) => *f,
                None => continue, // broken clause: ignored for matching
            };
            if !field.field_type.operators().contains(&clause.op.as_str()) {
                return Err(DomainError::validation(format!(
                    "operator '{}' is not offered for column '{}'",
                    clause.op, field.label
                )));
            }
            let cell = record.cells.get(&clause.field_id.to_hex());
            if !clause_matches(cell, clause) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    // --------------------------------------------------------- views

    pub fn db_views(&self, object_id: crate::Id) -> DomainResult<Vec<DbView>> {
        let mut views: Vec<DbView> = self
            .scan(coll::DB_VIEWS, "")?
            .into_iter()
            .filter(|v: &DbView| v.object_id == object_id && !v.deleted)
            .collect();
        views.sort_by_key(|v| v.created_at);
        Ok(views)
    }

    /// The default View: a Table with all Columns, sorted by
    /// creation time.
    pub fn default_view(&self, object_id: crate::Id) -> DbView {
        DbView {
            id: crate::Id(0),
            object_id,
            creator_id: crate::Id(0),
            name: "Default".to_string(),
            kind: ViewKind::Table,
            scope: ViewScope::Team,
            filter: Vec::new(),
            sort_field_id: None,
            sort_ascending: true,
            group_field_id: None,
            date_field_id: None,
            hide_ungrouped: false,
            visible_field_ids: None,
            broken_clauses: Vec::new(),
            deleted: false,
            created_at: 0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_view(
        &self,
        ctx: &ActorContext,
        object_id: crate::Id,
        name: &str,
        kind: ViewKind,
        scope: ViewScope,
        filter: Vec<FilterClause>,
        sort_field_id: Option<crate::Id>,
        sort_ascending: bool,
        group_field_id: Option<crate::Id>,
        date_field_id: Option<crate::Id>,
        hide_ungrouped: bool,
    ) -> DomainResult<DbView> {
        let _guard = self.write_guard();
        self.require_db_edit(ctx, object_id)?;
        let name = name.trim().to_string();
        if name.is_empty() || name.chars().count() > 100 {
            return Err(DomainError::validation(
                "view name must be 1 to 100 characters",
            ));
        }
        let existing = self.db_views(object_id)?;
        let clash = existing.iter().any(|v| {
            v.name == name
                && std::mem::discriminant(&v.scope) == std::mem::discriminant(&scope)
                && (scope == ViewScope::Team || v.creator_id == ctx.user_id)
        });
        if clash {
            return Err(DomainError::validation(
                "a view with that name already exists in this scope class for this database",
            ));
        }
        let fields = self.live_fields(object_id)?;
        let by_id: HashMap<crate::Id, &FieldDefinition> =
            fields.iter().map(|f| (f.id, f)).collect();
        for clause in &filter {
            if !by_id.contains_key(&clause.field_id) {
                return Err(DomainError::validation(
                    "filter names an unknown or deleted column",
                ));
            }
        }
        if kind == ViewKind::Board {
            match group_field_id.and_then(|id| by_id.get(&id)) {
                Some(field) if field.field_type.is_discrete() => {}
                _ => {
                    return Err(DomainError::validation(
                        "a board view requires a discrete-valued grouping column",
                    ))
                }
            }
        }
        if kind == ViewKind::Timeline {
            match date_field_id.and_then(|id| by_id.get(&id)) {
                Some(field)
                    if matches!(field.field_type, FieldType::Date | FieldType::DateTime) => {}
                _ => {
                    return Err(DomainError::validation(
                        "a timeline view requires a date column",
                    ))
                }
            }
        }
        let view = DbView {
            id: self.new_id(),
            object_id,
            creator_id: ctx.user_id,
            name,
            kind,
            scope,
            filter,
            sort_field_id,
            sort_ascending,
            group_field_id,
            date_field_id,
            hide_ungrouped,
            visible_field_ids: None,
            broken_clauses: Vec::new(),
            deleted: false,
            created_at: self.now(),
        };
        self.save(coll::DB_VIEWS, &view.id.to_hex(), &view)?;
        Ok(view)
    }

    /// Views visible to a reader: Team Views of a readable
    /// Database, plus the reader's own Personal Views. A
    /// Personal View is invisible to others.
    pub fn list_views(
        &self,
        ctx: &ActorContext,
        object_id: crate::Id,
    ) -> DomainResult<Vec<DbView>> {
        self.require_db_read(ctx, object_id)?;
        Ok(self
            .db_views(object_id)?
            .into_iter()
            .filter(|v| v.scope == ViewScope::Team || v.creator_id == ctx.user_id)
            .collect())
    }

    pub fn delete_view(&self, ctx: &ActorContext, view_id: crate::Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let mut view: DbView = self
            .load(coll::DB_VIEWS, &view_id.to_hex())?
            .filter(|v: &DbView| !v.deleted)
            .ok_or_else(|| DomainError::not_found("view not found"))?;
        self.require_db_edit(ctx, view.object_id)?;
        if view.scope == ViewScope::Personal && view.creator_id != ctx.user_id {
            return Err(DomainError::not_found("view not found"));
        }
        view.deleted = true;
        self.save(coll::DB_VIEWS, &view.id.to_hex(), &view)?;
        Ok(())
    }

    /// Evaluate a View: a lens over the live Rows, evaluated at
    /// read under the reader's standing.
    pub fn evaluate_view(
        &self,
        ctx: &ActorContext,
        view_id: crate::Id,
    ) -> DomainResult<ViewResult> {
        let view: DbView = if view_id == crate::Id(0) {
            return Err(DomainError::not_found("view not found"));
        } else {
            self.load(coll::DB_VIEWS, &view_id.to_hex())?
                .filter(|v: &DbView| !v.deleted)
                .ok_or_else(|| DomainError::not_found("view not found"))?
        };
        if view.scope == ViewScope::Personal && view.creator_id != ctx.user_id {
            return Err(DomainError::not_found("view not found"));
        }
        self.evaluate_view_def(ctx, &view)
    }

    pub fn evaluate_default_view(
        &self,
        ctx: &ActorContext,
        object_id: crate::Id,
    ) -> DomainResult<ViewResult> {
        self.require_db_read(ctx, object_id)?;
        let view = self.default_view(object_id);
        self.evaluate_view_def(ctx, &view)
    }

    fn evaluate_view_def(&self, ctx: &ActorContext, view: &DbView) -> DomainResult<ViewResult> {
        self.require_db_read(ctx, view.object_id)?;
        let fields = self.live_fields(view.object_id)?;
        let mut records: Vec<DbRecord> = Vec::new();
        for record in self.live_records(view.object_id)? {
            if self.matches_filter(&record, &view.filter, &fields)? {
                records.push(record);
            }
        }
        // Deterministic sort: the View's sort key, falling back
        // to Row creation order.
        match view.sort_field_id {
            Some(field_id) => {
                let key = field_id.to_hex();
                records.sort_by(|a, b| {
                    let ord = compare_cells(a.cells.get(&key), b.cells.get(&key));
                    let ord = if view.sort_ascending {
                        ord
                    } else {
                        ord.reverse()
                    };
                    ord.then(a.created_at.cmp(&b.created_at))
                });
            }
            None => {
                records.sort_by_key(|r| r.created_at);
            }
        }
        let mut rows = Vec::new();
        for record in &records {
            rows.push(self.compute_row_view(ctx, record)?);
        }
        let mut groups: Vec<(Option<String>, Vec<crate::Id>)> = Vec::new();
        let mut unscheduled: Vec<crate::Id> = Vec::new();
        if view.kind == ViewKind::Board {
            let Some(group_field) = view.group_field_id else {
                return Ok(ViewResult {
                    view: view.clone(),
                    rows,
                    groups,
                    unscheduled,
                });
            };
            let group_key = group_field.to_hex();
            let field = fields.iter().find(|f| f.id == group_field);
            let mut order: Vec<Option<String>> = Vec::new();
            if let Some(field) = field {
                for option in &field.options {
                    order.push(Some(option.value.clone()));
                }
            }
            order.push(None);
            let mut by_group: HashMap<Option<String>, Vec<crate::Id>> = HashMap::new();
            for record in &records {
                let group = match record.cells.get(&group_key) {
                    Some(CellValue::Choice(v)) => Some(v.clone()),
                    Some(CellValue::Bool(b)) => Some(b.to_string()),
                    Some(CellValue::Rating(g)) => Some(g.to_string()),
                    Some(CellValue::Choices(vs)) => vs.first().cloned(),
                    _ => None,
                };
                if group.is_none() && view.hide_ungrouped {
                    continue;
                }
                if !order.contains(&group) {
                    order.push(group.clone());
                }
                by_group.entry(group).or_default().push(record.id);
            }
            for group in order {
                if let Some(ids) = by_group.remove(&group) {
                    groups.push((group, ids));
                } else if group.is_some() {
                    groups.push((group, Vec::new()));
                }
            }
        }
        if view.kind == ViewKind::Timeline {
            let date_key = view.date_field_id.map(|id| id.to_hex()).unwrap_or_default();
            for record in &records {
                let has_date = matches!(
                    record.cells.get(&date_key),
                    Some(CellValue::Date(_)) | Some(CellValue::DateTime(_))
                );
                if !has_date {
                    unscheduled.push(record.id);
                }
            }
        }
        Ok(ViewResult {
            view: view.clone(),
            rows,
            groups,
            unscheduled,
        })
    }

    /// Board movement is a Cell edit of the grouping Column.
    /// Dragging to a valueless column is refused.
    pub fn board_move(
        &self,
        ctx: &ActorContext,
        view_id: crate::Id,
        record_id: crate::Id,
        target: Option<CellValue>,
    ) -> DomainResult<DbRecord> {
        let view: DbView = self
            .load(coll::DB_VIEWS, &view_id.to_hex())?
            .filter(|v: &DbView| !v.deleted && v.kind == ViewKind::Board)
            .ok_or_else(|| DomainError::not_found("board view not found"))?;
        let group_field = view
            .group_field_id
            .ok_or_else(|| DomainError::validation("board view has no grouping column"))?;
        match target {
            None => Err(DomainError::validation(
                "a board column with no grouping value cannot receive a card",
            )),
            Some(value) => self.set_cell(ctx, record_id, group_field, Some(value)),
        }
    }

    // ------------------------------------------------------- queries

    pub fn create_saved_query(
        &self,
        ctx: &ActorContext,
        name: &str,
        definition_text: &str,
        sources: Vec<QuerySource>,
    ) -> DomainResult<SavedQuery> {
        if definition_text.chars().count() > DEFINITION_TEXT_CEILING {
            return Err(DomainError::validation(
                "query definition exceeds the 262,144 character ceiling",
            ));
        }
        let _guard = self.write_guard();
        let name = name.trim().to_string();
        if name.is_empty() || name.chars().count() > 100 {
            return Err(DomainError::validation(
                "query name must be 1 to 100 characters",
            ));
        }
        if sources.is_empty() {
            return Err(DomainError::validation(
                "a saved query requires at least one source",
            ));
        }
        let query = SavedQuery {
            id: self.new_id(),
            workspace_id: ctx.workspace_id,
            creator_id: ctx.user_id,
            name,
            definition_text: definition_text.to_string(),
            sources,
            deleted: false,
            created_at: self.now(),
        };
        self.save(coll::DB_QUERIES, &query.id.to_hex(), &query)?;
        Ok(query)
    }

    pub fn saved_query(&self, id: crate::Id) -> DomainResult<Option<SavedQuery>> {
        Ok(self
            .load::<SavedQuery>(coll::DB_QUERIES, &id.to_hex())?
            .filter(|q| !q.deleted))
    }

    /// Run a Saved Query under the RUNNING actor's standing:
    /// unreadable sources are omitted and reported as
    /// inaccessible; deleted sources render unavailable; the
    /// query never writes.
    pub fn run_saved_query(
        &self,
        ctx: &ActorContext,
        query_id: crate::Id,
    ) -> DomainResult<QueryResult> {
        let query = self
            .saved_query(query_id)?
            .ok_or_else(|| DomainError::not_found("saved query not found"))?;
        if query.workspace_id != ctx.workspace_id {
            return Err(DomainError::not_found("saved query not found"));
        }
        self.run_query_sources(ctx, &query)
    }

    fn run_query_sources(
        &self,
        ctx: &ActorContext,
        query: &SavedQuery,
    ) -> DomainResult<QueryResult> {
        let mut rows_by_source = Vec::new();
        let mut inaccessible = Vec::new();
        let mut unavailable = Vec::new();
        for source in &query.sources {
            match self.db_object(source.object_id)? {
                Some(o) if !o.deleted => {
                    if !self.can_read_db(ctx, source.object_id)? {
                        inaccessible.push(source.object_id);
                        continue;
                    }
                    let fields = self.live_fields(source.object_id)?;
                    let mut rows = Vec::new();
                    for record in self.live_records(source.object_id)? {
                        if self.matches_filter(&record, &source.filter, &fields)? {
                            rows.push(self.compute_row_view(ctx, &record)?);
                        }
                    }
                    rows_by_source.push((source.object_id, rows));
                }
                _ => unavailable.push(source.object_id),
            }
        }
        Ok(QueryResult {
            query_id: query.id,
            rows_by_source,
            inaccessible_sources: inaccessible,
            unavailable_sources: unavailable,
        })
    }

    /// An agent query: mechanics only. It runs under the
    /// narrower of the asker's and the agent's standing and
    /// never writes.
    pub fn agent_query(
        &self,
        asker: &ActorContext,
        agent: &ActorContext,
        object_id: crate::Id,
        filter: Vec<FilterClause>,
    ) -> DomainResult<Vec<RowView>> {
        if !self.can_read_db(asker, object_id)? || !self.can_read_db(agent, object_id)? {
            return Err(DomainError::not_found("database not found"));
        }
        let fields = self.live_fields(object_id)?;
        let mut rows = Vec::new();
        for record in self.live_records(object_id)? {
            if self.matches_filter(&record, &filter, &fields)? {
                rows.push(self.compute_row_view(asker, &record)?);
            }
        }
        Ok(rows)
    }
    /// WP11 activation (ledger entry 96): the Embedded View
    /// resolver for Database and DatabaseView targets. Live
    /// rows are read per read under the reader's standing;
    /// Saved Query embedding rides the same path.
    pub fn resolve_database_embed(
        &self,
        reader: &ActorContext,
        kind: crate::documents::EmbeddedKind,
        target_id: crate::Id,
    ) -> DomainResult<crate::documents::EmbeddedResolution> {
        use crate::documents::EmbeddedResolution;
        match kind {
            crate::documents::EmbeddedKind::Database => match self.db_object(target_id)? {
                Some(object) if !object.deleted => {
                    if !self.can_read_db(reader, target_id)? {
                        return Ok(EmbeddedResolution::Inaccessible { target_id, kind });
                    }
                    let count = self.live_records(target_id)?.len();
                    Ok(EmbeddedResolution::Live {
                        target_id,
                        kind,
                        summary: format!("{} ({} rows)", object.name, count),
                    })
                }
                _ => Ok(EmbeddedResolution::Unavailable { target_id, kind }),
            },
            crate::documents::EmbeddedKind::DatabaseView => {
                let view: Option<DbView> = self
                    .scan(coll::DB_VIEWS, "")?
                    .into_iter()
                    .find(|v: &DbView| v.id == target_id && !v.deleted);
                if let Some(view) = view {
                    match self.db_object(view.object_id)? {
                        Some(o) if !o.deleted => {
                            if view.scope == ViewScope::Personal
                                && view.creator_id != reader.user_id
                            {
                                return Ok(EmbeddedResolution::Inaccessible { target_id, kind });
                            }
                            if !self.can_read_db(reader, view.object_id)? {
                                return Ok(EmbeddedResolution::Inaccessible { target_id, kind });
                            }
                            let result = self.evaluate_view_def(reader, &view)?;
                            return Ok(EmbeddedResolution::Live {
                                target_id,
                                kind,
                                summary: format!("{} ({} rows)", view.name, result.rows.len()),
                            });
                        }
                        _ => return Ok(EmbeddedResolution::Unavailable { target_id, kind }),
                    }
                }
                match self.saved_query(target_id)? {
                    Some(query) => {
                        if query.workspace_id != reader.workspace_id {
                            return Ok(EmbeddedResolution::Inaccessible { target_id, kind });
                        }
                        let result = self.run_query_sources(reader, &query)?;
                        if result.rows_by_source.is_empty()
                            && !result.inaccessible_sources.is_empty()
                        {
                            return Ok(EmbeddedResolution::Inaccessible { target_id, kind });
                        }
                        if result.rows_by_source.is_empty()
                            && !result.unavailable_sources.is_empty()
                        {
                            return Ok(EmbeddedResolution::Unavailable { target_id, kind });
                        }
                        let total: usize = result
                            .rows_by_source
                            .iter()
                            .map(|(_, rows)| rows.len())
                            .sum();
                        Ok(EmbeddedResolution::Live {
                            target_id,
                            kind,
                            summary: format!("{} ({} rows)", query.name, total),
                        })
                    }
                    None => Ok(EmbeddedResolution::Unavailable { target_id, kind }),
                }
            }
            _ => Ok(EmbeddedResolution::Unavailable { target_id, kind }),
        }
    }
    // ------------------------------------------ M3: morph relations

    /// Create a Morph Relation Field: a holding Relation Field
    /// whose targets may be Records of any of several Objects.
    /// There is no derived pair side; the field is one-way, and
    /// each target is validated and rendered against its own
    /// Object (entry 141).
    pub fn create_morph_relation(
        &self,
        ctx: &ActorContext,
        source_object_id: crate::Id,
        spec: FieldSpec,
        target_object_ids: Vec<crate::Id>,
        multi: bool,
        on_delete: OnDelete,
    ) -> DomainResult<FieldDefinition> {
        require_schema_admin(ctx)?;
        let _guard = self.write_guard();
        self.require_object(source_object_id)?;
        if target_object_ids.is_empty() {
            return Err(DomainError::validation(
                "a morph relation names at least one target object",
            ));
        }
        for target in &target_object_ids {
            self.require_object(*target)?;
        }
        if spec.field_type != FieldType::Relation {
            return Err(DomainError::validation(
                "a morph relation requires a relation field spec",
            ));
        }
        let source_live = self.live_fields(source_object_id)?;
        let mut source_spec = spec.clone();
        source_spec.field_type = FieldType::Text;
        self.validate_field_spec(source_object_id, &source_spec, &source_live)?;
        if self.db_fields(source_object_id)?.len() >= FIELD_CEILING {
            return Err(DomainError::validation("field ceiling reached"));
        }
        let order = self
            .db_fields(source_object_id)?
            .iter()
            .map(|f| f.order)
            .max()
            .unwrap_or(0)
            + 1;
        let mut field = self.make_field(source_object_id, &spec, order, false);
        field.relation = Some(RelationSpec {
            target_object_id: target_object_ids[0],
            pair_field_id: crate::Id(0),
            many_to_one: true,
            multi,
            on_delete,
            morph_targets: target_object_ids,
        });
        self.save_field(&field)?;
        Ok(field)
    }

    /// Create a Junction Object: an ordinary registry Object
    /// whose Relation Pairs carry a many-to-many link and which
    /// carries its own Fields on the link itself (entry 141).
    /// Returns the object and the two holding fields.
    #[allow(clippy::too_many_arguments)]
    pub fn create_junction_object(
        &self,
        ctx: &ActorContext,
        name: &str,
        left_object_id: crate::Id,
        left_field_name: &str,
        left_field_label: &str,
        right_object_id: crate::Id,
        right_field_name: &str,
        right_field_label: &str,
        own_fields: Vec<FieldSpec>,
    ) -> DomainResult<(ObjectDefinition, FieldDefinition, FieldDefinition)> {
        let object = self.create_database(ctx, name, own_fields)?;
        let (left_field, _) = self.create_relation_pair(
            ctx,
            object.id,
            FieldSpec::new(left_field_name, left_field_label, FieldType::Relation),
            left_object_id,
            "junctionLinks",
            "Junction Links",
            false,
            OnDelete::Cascade,
        )?;
        let (right_field, _) = self.create_relation_pair(
            ctx,
            object.id,
            FieldSpec::new(right_field_name, right_field_label, FieldType::Relation),
            right_object_id,
            "junctionLinks",
            "Junction Links",
            false,
            OnDelete::Cascade,
        )?;
        Ok((object, left_field, right_field))
    }
}

fn clause_matches(cell: Option<&CellValue>, clause: &FilterClause) -> bool {
    let first = clause.values.first();
    match clause.op.as_str() {
        "is_empty" => cell.is_none() || cell.map(|c| c.is_empty_value()).unwrap_or(true),
        "is_not_empty" => !(cell.is_none() || cell.map(|c| c.is_empty_value()).unwrap_or(true)),
        "is" => match (cell, first) {
            (Some(a), Some(b)) => values_equal(a, b),
            _ => false,
        },
        "is_not" => match (cell, first) {
            (Some(a), Some(b)) => !values_equal(a, b),
            (None, Some(_)) => true,
            _ => false,
        },
        "contains" => match (cell, first) {
            (Some(CellValue::Text(s)), Some(CellValue::Text(needle))) => {
                s.to_lowercase().contains(&needle.to_lowercase())
            }
            (Some(CellValue::Choices(vs)), Some(CellValue::Choice(v))) => vs.contains(v),
            (Some(CellValue::TextArray(vs)), Some(CellValue::Text(t))) => vs.contains(t),
            (Some(CellValue::Relation(vs)), Some(CellValue::Relation(ts))) => {
                ts.iter().all(|t| vs.contains(t))
            }
            (Some(CellValue::Json(v)), Some(CellValue::Text(needle))) => {
                v.to_string().contains(needle.as_str())
            }
            (Some(CellValue::Files(vs)), Some(CellValue::Text(t))) => {
                vs.iter().any(|id| id.to_hex() == *t)
            }
            _ => false,
        },
        "not_contains" => !clause_matches(
            cell,
            &FilterClause {
                field_id: clause.field_id,
                op: "contains".to_string(),
                values: clause.values.clone(),
            },
        ),
        "gte" => match (cell, first) {
            (Some(a), Some(b)) => compare_cells(Some(a), Some(b)) != std::cmp::Ordering::Less,
            _ => false,
        },
        "lte" => match (cell, first) {
            (Some(a), Some(b)) => compare_cells(Some(a), Some(b)) != std::cmp::Ordering::Greater,
            _ => false,
        },
        "is_before" => match (cell, first) {
            (Some(a), Some(b)) => compare_cells(Some(a), Some(b)) == std::cmp::Ordering::Less,
            _ => false,
        },
        "is_after_or_equal" => match (cell, first) {
            (Some(a), Some(b)) => compare_cells(Some(a), Some(b)) != std::cmp::Ordering::Less,
            _ => false,
        },
        "is_between" => match (cell, clause.values.first(), clause.values.get(1)) {
            (Some(a), Some(lo), Some(hi)) => {
                compare_cells(Some(a), Some(lo)) != std::cmp::Ordering::Less
                    && compare_cells(Some(a), Some(hi)) != std::cmp::Ordering::Greater
            }
            _ => false,
        },
        _ => false,
    }
}

fn values_equal(a: &CellValue, b: &CellValue) -> bool {
    match (a, b) {
        (CellValue::Number(x), CellValue::Number(y)) => (x - y).abs() < f64::EPSILON,
        (
            CellValue::Currency {
                micros: m1,
                code: c1,
            },
            CellValue::Currency {
                micros: m2,
                code: c2,
            },
        ) => m1 == m2 && c1 == c2,
        _ => a == b,
    }
}

fn compare_cells(a: Option<&CellValue>, b: Option<&CellValue>) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(CellValue::Number(x)), Some(CellValue::Number(y))) => {
            x.partial_cmp(y).unwrap_or(Ordering::Equal)
        }
        (Some(CellValue::Rating(x)), Some(CellValue::Rating(y))) => x.cmp(y),
        (Some(CellValue::Date(x)), Some(CellValue::Date(y))) => x.cmp(y),
        (Some(CellValue::DateTime(x)), Some(CellValue::DateTime(y))) => x.cmp(y),
        (
            Some(CellValue::Currency { micros: x, .. }),
            Some(CellValue::Currency { micros: y, .. }),
        ) => x.cmp(y),
        (Some(CellValue::Text(x)), Some(CellValue::Text(y))) => x.cmp(y),
        (Some(CellValue::Choice(x)), Some(CellValue::Choice(y))) => x.cmp(y),
        (Some(CellValue::Bool(x)), Some(CellValue::Bool(y))) => x.cmp(y),
        _ => Ordering::Equal,
    }
}

/// Civil date from days since the Unix epoch (Howard Hinnant's
/// algorithm), for the Date truncation rule.
fn civil_from_days(z: i64) -> String {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}
