//! Float64 uses native BEAM floats for finite numbers. Non-finite results
//! use three atoms, so host arithmetic and ordering require explicit handling.
use super::{Code, Generator, NodeId};

fn unary_math(name: &str) -> Option<&str> {
    let op = name
        .strip_prefix("core.type Float64.")?
        .strip_suffix("()")?;
    match op {
        "acos" | "asin" | "atan" | "ceil" | "cos" | "cosh" | "exp" | "floor" | "log" | "log10"
        | "sin" | "sinh" | "sqrt" | "tan" | "tanh" => Some(op),
        _ => None,
    }
}

impl Generator<'_> {
    pub(super) fn integer_float_helper(&self) {
        self.helpers.borrow_mut().insert("defp temper_integer_float(n) when abs(n) <= 9007199254740991, do: :erlang.float(n)\ndefp temper_integer_float(_), do: throw(:temper_bubble)");
    }
    pub(super) fn float_arithmetic(&self) {
        self.helpers.borrow_mut().extend([
            include_str!("float_arithmetic.ex").trim_end(),
            include_str!("float_negative.ex").trim_end(),
        ]);
    }
    pub(super) fn float_method(
        &self,
        id: NodeId,
        q: &str,
        receiver: NodeId,
        args: &[NodeId],
        lines: &mut Vec<String>,
    ) -> Code {
        match (q, args) {
            ("core.type String.toFloat64()", []) => {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("parse_float.ex").trim_end());
                Ok(format!(
                    "temper_parse_float({})",
                    self.eval(receiver, lines)?
                ))
            }
            ("core.type Int32.toFloat64()" | "core.type Int64.toFloat64Unsafe()", []) => {
                Ok(format!(":erlang.float({})", self.eval(receiver, lines)?))
            }
            ("core.type Int64.toFloat64()", []) => {
                self.integer_float_helper();
                Ok(format!(
                    "temper_integer_float({})",
                    self.eval(receiver, lines)?
                ))
            }
            ("core.type Float64.sign()", []) => {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("float_sign.ex").trim_end());
                Ok(format!(
                    "temper_float_sign({})",
                    self.eval(receiver, lines)?
                ))
            }
            ("core.type Float64.toInt32Unsafe()" | "core.type Float64.toInt64Unsafe()", []) => {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("float_integer.ex").trim_end());
                let bounds = if q == "core.type Float64.toInt32Unsafe()" {
                    "-2147483648, 2147483647"
                } else {
                    "-9223372036854775808, 9223372036854775807"
                };
                Ok(format!(
                    "temper_float_integer({}, {bounds})",
                    self.eval(receiver, lines)?
                ))
            }
            ("core.type Float64.toInt32()" | "core.type Float64.toInt64()", []) => {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("float_checked.ex").trim_end());
                let bits = if q == "core.type Float64.toInt32()" {
                    32
                } else {
                    64
                };
                Ok(format!(
                    "temper_checked_integer({}, {bits})",
                    self.eval(receiver, lines)?
                ))
            }
            ("core.type Float64.atan2()", [x]) => {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("float_atan2.ex").trim_end());
                Ok(format!(
                    "temper_atan2({}, {})",
                    self.eval(receiver, lines)?,
                    self.eval(*x, lines)?
                ))
            }
            ("core.type Float64.min()" | "core.type Float64.max()", [other]) => {
                self.helpers.borrow_mut().extend([
                    include_str!("float_limit.ex").trim_end(),
                    include_str!("float_compare.ex").trim_end(),
                    include_str!("compare.ex").trim_end(),
                ]);
                let op = if q.ends_with(".max()") { "max" } else { "min" };
                Ok(format!(
                    "temper_limit(:{op}, {}, {})",
                    self.eval(receiver, lines)?,
                    self.eval(*other, lines)?
                ))
            }
            ("core.type Float64.expm1()", []) => {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("float_expm1.ex").trim_end());
                Ok(format!("temper_expm1({})", self.eval(receiver, lines)?))
            }
            ("core.type Float64.log1p()", []) => {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("float_log1p.ex").trim_end());
                Ok(format!("temper_log1p({})", self.eval(receiver, lines)?))
            }
            ("core.type Float64.round()", []) => {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("float_round.ex").trim_end());
                Ok(format!("temper_round({})", self.eval(receiver, lines)?))
            }
            (name, []) if let Some(op) = unary_math(name) => {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("float_math.ex").trim_end());
                Ok(format!(
                    "temper_math(:{op}, {})",
                    self.eval(receiver, lines)?
                ))
            }
            ("core.type Float64.abs()", []) => {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("float_abs.ex").trim_end());
                Ok(format!("temper_magnitude({})", self.eval(receiver, lines)?))
            }
            ("core.type Float64.near()", [_, ..]) if args.len() <= 3 => {
                self.float_arithmetic();
                self.helpers.borrow_mut().extend([
                    include_str!("float_near.ex").trim_end(),
                    include_str!("float_abs.ex").trim_end(),
                ]);
                let mut values = vec![self.eval(receiver, lines)?];
                for &arg in args {
                    values.push(self.eval(arg, lines)?);
                }
                values.resize(4, "nil".into());
                Ok(format!("temper_near({})", values.join(", ")))
            }
            ("core.type Float64.toString()", []) => {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("float_string.ex").trim_end());
                Ok(format!(
                    "temper_float_string({})",
                    self.eval(receiver, lines)?
                ))
            }
            _ => Err(self.unsupported(id, q)),
        }
    }
}
