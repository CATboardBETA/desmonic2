use crate::parse::Preprocessor;
use crate::parse::{PExpr, Statement};
use std::collections::HashMap;
use std::ops::{Add, Div, Mul, Neg, Sub};
use std::slice;

#[derive(Clone, Debug, PartialEq)]
pub enum Def {
    Err,
    Num(f32),
    Str(String),
    Deffed,
}

impl Neg for Def {
    type Output = Def;

    fn neg(self) -> Self::Output {
        if let Self::Num(v) = self {
            Self::Num(-v)
        } else {
            self
        }
    }
}

impl Add for Def {
    type Output = Def;

    fn add(self, rhs: Self) -> Self::Output {
        if let Self::Num(lhs) = self
            && let Self::Num(rhs) = rhs
        {
            Self::Num(lhs + rhs)
        } else {
            Self::Err
        }
    }
}

impl Sub for Def {
    type Output = Def;

    fn sub(self, rhs: Self) -> Self::Output {
        if let Self::Num(lhs) = self
            && let Self::Num(rhs) = rhs
        {
            Self::Num(lhs - rhs)
        } else {
            Self::Err
        }
    }
}

impl Mul for Def {
    type Output = Def;

    fn mul(self, rhs: Self) -> Self::Output {
        if let Self::Num(lhs) = self
            && let Self::Num(rhs) = rhs
        {
            Self::Num(lhs * rhs)
        } else {
            Self::Err
        }
    }
}

impl Div for Def {
    type Output = Def;

    fn div(self, rhs: Self) -> Self::Output {
        if let Self::Num(lhs) = self
            && let Self::Num(rhs) = rhs
        {
            Self::Num(lhs / rhs)
        } else {
            Self::Err
        }
    }
}

pub fn preprocess(stmts: &[Statement]) -> (Vec<Statement>, HashMap<String, Def>, Vec<String>) {
    let mut new = Vec::new();
    let mut defs = HashMap::new();
    let mut errs = Vec::new();

    let mut stmt_iter = stmts.iter();

    while let Some(stmt) = stmt_iter.next() {
        preprocess_one(stmt, &mut stmt_iter, &mut new, &mut defs, &mut errs);
    }

    (new, defs, errs)
}

fn preprocess_one(
    stmt: &Statement,
    stmt_iter: &mut slice::Iter<Statement>,
    new: &mut Vec<Statement>,
    defs: &mut HashMap<String, Def>,
    errs: &mut Vec<String>,
) {
    if let Statement::Preprocessor(prep) = stmt {
        match prep {
            Preprocessor::Define(n, v) => {
                if let Some(v) = v {
                    defs.insert(n.clone(), eval_pexpr(v, defs, errs));
                } else {
                    defs.insert(n.clone(), Def::Deffed);
                }
            }
            Preprocessor::Undef(v) => {
                defs.remove(v);
            }
            Preprocessor::IfDef(v) => {
                let mut had_endif = true;
                let deffed = defs.get(v).is_some();
                for stmt in stmt_iter.by_ref() {
                    if let Statement::Preprocessor(prep) = stmt
                        && matches!(prep, Preprocessor::EndIf)
                    {
                        had_endif = false;
                        break;
                    } else if deffed {
                        let (mut new_exprs, new_defs, mut new_errs) =
                            preprocess(slice::from_ref(stmt));
                        new.append(&mut new_exprs);
                        defs.extend(new_defs);
                        errs.append(&mut new_errs)
                    }
                }
                if had_endif {
                    errs.push("IFDEF without matching ENDIF!".to_owned())
                }
            }
            Preprocessor::IfNDef(v) => {
                let mut had_endif = true;
                let deffed = defs.get(v).is_some();
                for stmt in stmt_iter.by_ref() {
                    if let Statement::Preprocessor(prep) = stmt
                        && matches!(prep, Preprocessor::EndIf)
                    {
                        had_endif = false;
                        break;
                    } else if !deffed {
                        let (mut new_exprs, new_defs, mut new_errs) =
                            preprocess(slice::from_ref(stmt));
                        new.append(&mut new_exprs);
                        defs.extend(new_defs);
                        errs.append(&mut new_errs)
                    }
                }
                if had_endif {
                    errs.push("IFDEF without matching ENDIF!".to_owned())
                }
            }
            Preprocessor::EndIf => errs.push("Mismatched `#ENDIF`".to_owned()),
        }
    } else {
        new.push(stmt.clone());
    }
}

fn eval_pexpr(e: &PExpr, defs: &HashMap<String, Def>, errs: &mut Vec<String>) -> Def {
    match e {
        PExpr::Num(n) => Def::Num(*n),
        PExpr::Var(n) => {
            if let Some(v) = defs.get(n) {
                v.clone()
            } else {
                errs.push(format!("Preprocessor variable `{n}` not found."));
                Def::Err
            }
        }
        PExpr::Neg(e) => -eval_pexpr(e, defs, errs),
        PExpr::Add(lhs, rhs) => eval_pexpr(lhs, defs, errs) + eval_pexpr(rhs, defs, errs),
        PExpr::Sub(lhs, rhs) => eval_pexpr(lhs, defs, errs) - eval_pexpr(rhs, defs, errs),
        PExpr::Mul(lhs, rhs) => eval_pexpr(lhs, defs, errs) * eval_pexpr(rhs, defs, errs),
        PExpr::Div(lhs, rhs) => eval_pexpr(lhs, defs, errs) / eval_pexpr(rhs, defs, errs),
        PExpr::Exp(lhs, rhs) => {
            if let Def::Num(lhs) = eval_pexpr(lhs, defs, errs)
                && let Def::Num(rhs) = eval_pexpr(rhs, defs, errs)
            {
                Def::Num(lhs.powf(rhs))
            } else {
                errs.push("Exponential must be of a num to a num".to_owned());
                Def::Err
            }
        }
        PExpr::Str(s) => Def::Str(s.clone()),
    }
}
