use crate::parse::Preprocessor;
use crate::parse::{PExpr, Statement};
use std::collections::HashMap;
use std::fmt::{Display, Formatter};
use std::ops::{Add, Div, Mul, Neg, Sub};

#[derive(Clone, Debug, PartialEq)]
pub enum Def {
    Err,
    Num(f32),
    Str(String),
    List(Vec<Def>),
    Deffed,
}

impl Display for Def {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Def::Err => write!(f, "-1"),
            Def::Num(n) => write!(f, "{n}"),
            Def::Str(s) => write!(f, "{s}"),
            Def::List(l) => write!(f, "[{}]", l.iter().map(Self::to_string).collect::<Vec<_>>().join(", ")),
            Def::Deffed => write!(f, "1"),
        }
    }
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

pub fn preprocess(
    stmts: &mut [(Statement, HashMap<String, Def>)],
    init_defs: &mut HashMap<String, Def>,
) -> (Vec<(Statement, HashMap<String, Def>)>, Vec<String>) {
    let mut new = Vec::new();
    let mut errs = Vec::new();

    let mut stmt_iter = stmts.iter().cloned();

    while let Some((stmt, ref mut defs)) = stmt_iter.next() {
        preprocess_one(&stmt, &mut stmt_iter, init_defs, &mut new, &mut errs);
        *defs = init_defs.clone();
    }

    (new, errs)
}

fn preprocess_one(
    stmt: &Statement,
    stmt_iter: &mut (impl Iterator<Item = (Statement, HashMap<String, Def>)> + Clone),
    defs: &mut HashMap<String, Def>,
    new: &mut Vec<(Statement, HashMap<String, Def>)>,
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
                while let Some((stmt, new_defs)) = stmt_iter.by_ref().next() {
                    if let Statement::Preprocessor(prep) = stmt.clone()
                        && matches!(prep, Preprocessor::EndIf)
                    {
                        had_endif = false;
                        break;
                    } else if deffed {
                        defs.extend(new_defs);
                        preprocess_one(&stmt, stmt_iter, defs, new, errs);
                    }
                }
                if had_endif {
                    errs.push("IFDEF without matching ENDIF!".to_owned())
                }
            }
            Preprocessor::IfNDef(v) => {
                let mut had_endif = true;
                let deffed = defs.get(v).is_some();
                while let Some((stmt, new_defs)) = stmt_iter.by_ref().next() {
                    if let Statement::Preprocessor(prep) = stmt.clone()
                        && matches!(prep, Preprocessor::EndIf)
                    {
                        had_endif = false;
                        break;
                    } else if !deffed {
                        defs.extend(new_defs);
                        preprocess_one(&stmt, stmt_iter, defs, new, errs);
                    }
                }
                if had_endif {
                    errs.push("IFNDEF without matching ENDIF!".to_owned())
                }
            }
            Preprocessor::EndIf => errs.push("Mismatched `#ENDIF`".to_owned()),
            Preprocessor::For(index, from, to) => {
                if let Def::Num(from) =
                    eval_pexpr(from.as_ref().unwrap_or(&PExpr::Num(0.)), defs, errs)
                    && let Def::Num(to) = eval_pexpr(to, defs, errs)
                {
                    let from = from.round() as usize;
                    let to = to.round() as usize;

                    let mut had_endfor = true;
                    for i in from..to {
                        defs.insert(index.clone(), Def::Num(i as f32));
                        let mut iter = stmt_iter.clone();
                        while let Some((stmt, new_defs)) = iter.next() {
                            if let Statement::Preprocessor(prep) = stmt.clone()
                                && matches!(prep, Preprocessor::EndFor)
                            {
                                had_endfor = false;
                                break;
                            } else {
                                defs.extend(new_defs);
                                preprocess_one(&stmt, &mut iter, defs, new, errs);
                            }
                        }
                    }

                    stmt_iter.next();
                    stmt_iter.next();

                    if had_endfor {
                        errs.push("FOR without matching ENDFOR!".to_owned())
                    }
                } else {
                    errs.push("FOR must have integral bounds".to_owned());
                    let mut had_endfor = true;
                    for (stmt, _new_defs) in stmt_iter.by_ref() {
                        if let Statement::Preprocessor(prep) = stmt
                            && matches!(prep, Preprocessor::EndFor)
                        {
                            had_endfor = false;
                            break;
                        }
                    }
                    if had_endfor {
                        errs.push("FOR without matching ENDFOR!".to_owned())
                    }
                };
            }
            Preprocessor::EndFor => errs.push("Mismatched `#ENDFOR`".to_owned()),
            Preprocessor::ForList(index, l) => {
                let mut had_endfor = true;
                let l = if let PExpr::List(l) = *l.clone(){
                    l.iter().map(|x| eval_pexpr(x, defs, errs)).collect()
                } else if let PExpr::Var(v) = *l.clone() {
                    if let Some(d) = defs.get(&v) && let Def::List(l) = d {
                        l.clone()
                    } else {
                        errs.push("Can only iterate in the preprocessor over a list literal or a variable containing a list.".to_owned());
                        return;
                    }
                } else {
                    errs.push("Can only iterate in the preprocessor over a list literal or a variable containing a list.".to_owned());
                    return;
                };
                for x in l {
                    defs.insert(index.clone(), x);

                    let mut iter = stmt_iter.clone();
                    while let Some((stmt, new_defs)) = iter.next() {
                        if let Statement::Preprocessor(prep) = stmt.clone()
                            && matches!(prep, Preprocessor::EndFor)
                        {
                            had_endfor = false;
                            break;
                        } else {
                            defs.extend(new_defs);
                            preprocess_one(&stmt, &mut iter, defs, new, errs);
                        }
                    }
                }


                stmt_iter.next();
                stmt_iter.next();

                if had_endfor {
                    errs.push("FOR without matching ENDFOR!".to_owned())
                }
            }
        }
    } else if let Statement::Styled { stmts, style } = stmt {
        let (stmts, mut new_errs) = preprocess(&mut stmts.clone(), defs);
        errs.append(&mut new_errs);
        new.push((Statement::Styled { style: style.clone(), stmts }, defs.clone()));
    } else if let Statement::Folder(name, stmts) = stmt {
        let (stmts, mut new_errs) = preprocess(&mut stmts.clone(), defs);
        errs.append(&mut new_errs);
        new.push((Statement::Folder(name.clone(), stmts), defs.clone()));
    } else {
        new.push((stmt.clone(), defs.clone()));
    }
}

pub fn eval_pexpr(e: &PExpr, defs: &HashMap<String, Def>, errs: &mut Vec<String>) -> Def {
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
        PExpr::List(l) => Def::List(l.iter().map(|x| eval_pexpr(x, defs, errs)).collect()),
        PExpr::Index(l, i) => {
            let i = eval_pexpr(i, defs, errs);
            let i = if let Def::Num(n) = i {
                n.round() as usize
            } else {
                errs.push("Can only index a preprocessor expression with a number.".to_owned());
                return Def::Err;
            };
            match eval_pexpr(l, defs, errs) {
                Def::List(l) => {
                    if let Some(x) = l.get(i)  {
                        x.clone()
                    } else {
                        errs.push(format!("Preprocessor list does not contain index `{}`", i));
                        Def::Err
                    }
                },
                _ => {
                    errs.push("Preprocessor can only index into a list.".to_owned());
                    Def::Err
                }
            }
        }
    }
}