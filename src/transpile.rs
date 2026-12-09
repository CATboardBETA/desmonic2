use crate::parse::{Comparison, Dot, Expr, Index, Statement, SwitchCase};
use crate::preprocess::Def;
use crate::type_check::{BUILTIN_FUNCS, ExprType, StructStorage};
use convert_case::ccase;
use regex::{Captures, regex};
use serde_json::Value;
use std::collections::HashMap;
use std::ops::Deref;
use std::sync::atomic::{AtomicI32, Ordering};

static FOR_ID: AtomicI32 = AtomicI32::new(0);
static SWITCH_ID: AtomicI32 = AtomicI32::new(0);
pub static STRUCT_ID: AtomicI32 = AtomicI32::new(0);

#[derive(Debug)]
pub struct DesmoExpr {
    pub id: i32,
    pub folder_id: Option<i32>,
    pub content: String,
    pub other: HashMap<String, Value>,
}

pub fn transpile_many(
    stmts: Vec<(Statement, HashMap<String, Def>)>,
    fn_name: Option<(
        &String,
        &Vec<(String, ExprType)>,
        &Option<HashMap<String, String>>,
    )>,
    init_id: i32,
    fold_id: Option<i32>,
) -> Vec<DesmoExpr> {
    let mut exprs = vec![];
    let mut id = init_id;
    for (stmt, prep_defs) in stmts {
        match stmt {
            Statement::Expr(e) => {
                let e = tr((&e, &prep_defs), fn_name, &mut exprs, &mut (id, fold_id));
                exprs.push(DesmoExpr {
                    id,
                    folder_id: fold_id,
                    content: e,
                    other: hm(),
                });
                id += 1;
            }
            Statement::Def(n_og, mut e) => {
                let n = {
                    let replaced = n_og.replace('_', "");
                    let replaced = if let Some((fn_name, _params, rename_only)) = fn_name
                        && rename_only
                            .clone()
                            .is_none_or(|x| x.contains_key(&replaced))
                    {
                        format!("{fn_name}{replaced}")
                    } else {
                        replaced
                    };
                    let (first, rest) = replaced.split_at(1);
                    let rest = if rest.is_empty() {
                        String::new()
                    } else {
                        format!("_{{{rest}}}")
                    };
                    format!("{first}{rest}")
                };
                if let Expr::Struct(_s_name, fields) = &mut e {
                    // Defined by `tr`, so we just have to call that. No need to add more
                    // `DesmoExprs` to the list.
                    fields.iter_mut().for_each(|field| {
                        *field = (
                            ccase!(camel, format!("{}_{}", &n_og, &field.0)),
                            field.1.clone(),
                        )
                    });
                    tr((&e, &prep_defs), fn_name, &mut exprs, &mut (id, fold_id));
                    id += 1
                } else {
                    let val = format!(
                        "{}={}",
                        n,
                        tr((&e, &prep_defs), fn_name, &mut exprs, &mut (id, fold_id))
                    );
                    exprs.push(DesmoExpr {
                        id,
                        folder_id: fold_id,
                        content: val,
                        other: hm(),
                    });
                    id += 1;
                }
            }
            Statement::Fn {
                ref name,
                ref params,
                body,
            } => {
                let Some((last, body)) = body.split_last() else {
                    unreachable!()
                };
                let f_id = if let Some(fold_id) = fold_id {
                    fold_id
                } else {
                    let f_id = id;
                    let mut other = hm();
                    other.insert("collapsed".to_string(), Value::Bool(true));
                    exprs.push(DesmoExpr {
                        id: f_id,
                        folder_id: None,
                        content: format!("\\folder Function `{name}`"),
                        other,
                    });
                    id += 1;
                    f_id
                };
                let mut other = hm();
                other.insert("hidden".to_string(), Value::Bool(true));
                let fn_name2 = Some((
                    name,
                    params,
                    &Some(
                        body.iter()
                            .map(|def| {
                                let Statement::Def(n, _) = def else {
                                    unreachable!()
                                };
                                (
                                    n.clone(),
                                    if let Some(fn_name) = fn_name {
                                        format!(
                                            "{}for{}{}",
                                            fn_name.0,
                                            FOR_ID.load(Ordering::Relaxed),
                                            n
                                        )
                                    } else {
                                        format!("for{}{}", FOR_ID.load(Ordering::Relaxed), n)
                                    },
                                )
                            })
                            .collect(),
                    ),
                ));
                exprs.append(
                    &mut transpile_many(
                        body.iter()
                            .map(|x| (x.clone(), prep_defs.clone()))
                            .collect::<Vec<_>>(),
                        fn_name2,
                        id,
                        Some(f_id),
                    )
                    .into_iter()
                    .map(|mut e| {
                        e.other = other.clone();
                        e
                    })
                    .collect(),
                );
                id += 1;
                let Statement::Expr(e) = last else {
                    unreachable!()
                };
                let params_fmt = params
                    .iter()
                    .map(|s| {
                        let replaced = s.0.replace('_', "");
                        let (first, rest) = replaced.split_at(1);
                        let rest = if rest.is_empty() {
                            String::new()
                        } else {
                            format!("_{{{rest}}}")
                        };
                        format!("{first}{rest}")
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                let name_fmt = {
                    let replaced = name.replace('_', "");
                    let (first, rest) = replaced.split_at(1);
                    let rest = if rest.is_empty() {
                        String::new()
                    } else {
                        format!("_{{{rest}}}")
                    };
                    format!("{first}{rest}")
                };
                let val = tr((e, &prep_defs), fn_name2, &mut exprs, &mut (id, fold_id));
                exprs.push(DesmoExpr {
                    id,
                    folder_id: Some(f_id),
                    content: format!("{}\\left({}\\right)={}", name_fmt, params_fmt, val),
                    other,
                });
                id += 1;
            }
            Statement::Styled { stmts, style } => {
                let re = regex!(r#"##[_a-zA-Z][_a-zA-Z0-9]*##"#);
                let new = transpile_many(stmts, fn_name, id, fold_id);
                let len = new.len();
                exprs.extend(new.into_iter().map(|mut x| {
                    // pretty sure this only works for one level of nesting but whatever
                    x.other.extend({
                        let mut new = hm();
                        let mut nested = hm();
                        for (k, v) in style.iter() {
                            let v = v.replace("\\\\", "\\");
                            let v = re
                                .replace_all(&v, |caps: &Captures| {
                                    match prep_defs
                                        .get(
                                            caps[0].to_owned().strip_circumfix("##", "##").unwrap(),
                                        )
                                        .unwrap()
                                    {
                                        Def::Err => "0".to_string(),
                                        Def::Num(n) => n.to_string(),
                                        Def::Str(s) => s.clone(),
                                        Def::Deffed => "1".to_string(),
                                    }
                                })
                                .to_string();
                            if k.len() > 1 {
                                for x in k[1..].iter() {
                                    nested.insert(
                                        x.clone(),
                                        (k[0].clone(), Value::String(v.clone())),
                                    );
                                }
                            } else {
                                new.insert(k[0].clone(), Value::String(v.clone()));
                            }
                        }
                        let mut objs: HashMap<String, HashMap<String, Value>> = hm();
                        for nest in nested {
                            #[allow(clippy::map_entry)]
                            if objs.contains_key(&nest.1.0) {
                                objs.get_mut(&nest.1.0).unwrap().insert(nest.0, nest.1.1);
                            } else {
                                let mut it = hm();
                                it.insert(nest.0, nest.1.1);
                                objs.insert(nest.1.0, it);
                            }
                        }
                        new.extend(
                            objs.into_iter()
                                .map(|(k, v)| (k, serde_json::to_value(v).unwrap())),
                        );
                        new
                    });
                    x
                }));
                id += len as i32;
            }
            Statement::Implicit(ref lhs, cmp, ref rhs) => {
                let lhs = tr((lhs, &prep_defs), fn_name, &mut exprs, &mut (id, fold_id));

                let rhs = tr((rhs, &prep_defs), fn_name, &mut exprs, &mut (id, fold_id));
                exprs.push(DesmoExpr {
                    id,
                    folder_id: fold_id,
                    content: format!("{}{}{}", lhs, cmp, rhs),
                    other: hm(),
                });
                id += 1
            }
            Statement::Struct(..) => {
                // Struct definitions don't transpile into anything. They are only used by the
                // Desmonic type checker.
            }
            Statement::Ticker(acts, ms) => {
                let content = format!(
                    "\\ticker {} {}",
                    tr((&ms, &prep_defs), fn_name, &mut exprs, &mut (id, fold_id)),
                    acts.iter()
                        .map(|x| tr((x, &prep_defs), fn_name, &mut exprs, &mut (id, fold_id)))
                        .collect::<Vec<_>>()
                        .join(",")
                );
                exprs.push(DesmoExpr {
                    id,
                    folder_id: fold_id,
                    content,
                    other: hm(),
                })
            }
            Statement::Note(s) => exprs.push(DesmoExpr {
                id,
                folder_id: fold_id,
                content: format!("\\text {}", unescaper::unescape_lossy(&s)),
                other: hm(),
            }),
            Statement::Folder(name, stmts) => {
                let f_id = id;
                let mut other = hm();
                other.insert("collapsed".to_string(), Value::Bool(true));
                exprs.push(DesmoExpr {
                    id: f_id,
                    folder_id: None,
                    content: format!("\\folder {name}"),
                    other,
                });
                id += 1;
                let mut other = hm();
                other.insert("hidden".to_string(), Value::Bool(true));
                exprs.extend(transpile_many(stmts, fn_name, id, Some(f_id)))
            }
            Statement::Preprocessor(_) => {
                unreachable!("Preprocessor call not eliminated in preprocess pass!")
            }
        }
    }
    exprs
}

fn tr(
    e: (&Expr, &HashMap<String, Def>),
    fn_name: Option<(
        &String,
        &Vec<(String, ExprType)>,
        &Option<HashMap<String, String>>,
    )>,
    exprs: &mut Vec<DesmoExpr>,
    ids: &mut (i32, Option<i32>),
) -> String {
    let (e, prep_defs) = e;
    match e {
        Expr::Num(n) => n.to_string(),
        Expr::Neg(x) => format!("-{}", tr((x, prep_defs), fn_name, exprs, ids)),
        Expr::Add(a, b) => format!(
            "{}+{}",
            tr((a, prep_defs), fn_name, exprs, ids),
            tr((b, prep_defs), fn_name, exprs, ids)
        ),
        Expr::Sub(a, b) => format!(
            "{}-{}",
            tr((a, prep_defs), fn_name, exprs, ids),
            tr((b, prep_defs), fn_name, exprs, ids)
        ),
        Expr::Mul(a, b) => format!(
            "\\left({}\\right)\\left({}\\right)",
            tr((a, prep_defs), fn_name, exprs, ids),
            tr((b, prep_defs), fn_name, exprs, ids)
        ),
        Expr::Div(n, d) => format!(
            "\\frac{{{}}}{{{}}}",
            tr((n, prep_defs), fn_name, exprs, ids),
            tr((d, prep_defs), fn_name, exprs, ids)
        ),
        Expr::Exp(b, e) => format!(
            "\\left({}\\right)^{{{}}}",
            tr((b, prep_defs), fn_name, exprs, ids),
            tr((e, prep_defs), fn_name, exprs, ids)
        ),
        Expr::Var(s) => {
            // Special casing for dt (ticker delta time)
            if s != "dt" && s != "width" && s != "height" {
                if prep_defs.contains_key(s) {
                    let v = prep_defs.get(s).unwrap();
                    match v {
                        Def::Err => "-1".to_owned(),
                        Def::Str(_) => "0".to_owned(),
                        Def::Num(n) => n.to_string(),
                        Def::Deffed => "1".to_owned(),
                    }
                } else {
                    let replaced = s.replace('_', "");
                    let replaced = if let Some((fn_name, params, rename_only)) = fn_name
                        && rename_only.clone().is_none_or(|x| x.contains_key(s))
                        && !params.iter().find(|(n, _)| n == s).is_some()
                    {
                        format!("{fn_name}{replaced}")
                    } else {
                        replaced
                    };
                    let (first, rest) = replaced.split_at(1);
                    let rest = if rest.is_empty() {
                        String::new()
                    } else {
                        format!("_{{{rest}}}")
                    };

                    format!("{first}{rest}")
                }
            } else {
                format!("\\operatorname{{{s}}}")
            }
        }
        Expr::If {
            cmp,
            body,
            elifs,
            elsee,
        } => {
            let cmp_match = |Comparison(lhs, c1, mhs, rhs): &Comparison,
                             exprs: &mut Vec<DesmoExpr>,
                             ids: &mut (i32, Option<i32>)|
             -> String {
                let rhs = if let Some((c2, rhs)) = rhs {
                    format!("{}{}", c2, tr((rhs, prep_defs), fn_name, exprs, ids))
                } else {
                    String::new()
                };
                format!(
                    "{}{}{}{}",
                    tr((lhs, prep_defs), fn_name, exprs, ids),
                    c1,
                    tr((mhs, prep_defs), fn_name, exprs, ids),
                    rhs
                )
            };
            let elifs = elifs
                .iter()
                .map(|el| {
                    format!(
                        ",{}:{}",
                        cmp_match(&el.cmp, exprs, ids),
                        tr((&el.body, prep_defs), fn_name, exprs, ids)
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            let elsee = elsee.as_ref().map_or_else(String::new, |body| {
                format!(",{}", tr((body, prep_defs), fn_name, exprs, ids))
            });
            format!(
                "\\left\\{{{}:{}{}{}\\right\\}}",
                cmp_match(cmp, exprs, ids),
                tr((body, prep_defs), fn_name, exprs, ids),
                elifs,
                elsee
            )
        }
        Expr::List(l) => {
            let inner = l
                .iter()
                .map(|x| tr((x, prep_defs), fn_name, exprs, ids))
                .collect::<Vec<_>>()
                .join(",");
            format!("\\left[{inner}\\right]")
        }
        Expr::Point(x, y) => {
            format!(
                "\\left({},{}\\right)",
                tr((x, prep_defs), fn_name, exprs, ids),
                tr((y, prep_defs), fn_name, exprs, ids)
            )
        }
        Expr::Point3(x, y, z) => {
            format!(
                "\\left({},{},{}\\right)",
                tr((x, prep_defs), fn_name, exprs, ids),
                tr((y, prep_defs), fn_name, exprs, ids),
                tr((z, prep_defs), fn_name, exprs, ids)
            )
        }
        Expr::Call(name, params_og) => {
            let params = params_og
                .iter()
                .map(|x| tr((x, prep_defs), fn_name, exprs, ids))
                .collect::<Vec<_>>()
                .join(",");
            if !BUILTIN_FUNCS.contains_key(name) {
                // User defined function
                let name = ident_ify(name);
                format!("{name}\\left({params}\\right)")
            } else {
                // Builtin function
                let name = BUILTIN_FUNCS[name].2.clone();
                if name != "log" {
                    format!("\\operatorname{{{name}}}\\left({params}\\right)")
                } else {
                    format!(
                        "\\operatorname{{{}}}_{{{}}}\\left({}\\right)",
                        name,
                        tr((&params_og[0], prep_defs), fn_name, exprs, ids),
                        tr((&params_og[1], prep_defs), fn_name, exprs, ids)
                    )
                }
            }
        }
        Expr::For { iters, body } => {
            let iters = iters
                .iter()
                .map(|(i, o)| format!("{}={}", i, tr((o, prep_defs), fn_name, exprs, ids)))
                .collect::<Vec<_>>()
                .join(",");
            let Some((last, rest)) = body.split_last() else {
                unreachable!()
            };
            let Statement::Expr(last) = last else {
                unreachable!()
            };
            // incredible var names, I know
            let fn_name_pt3 = rest
                .iter()
                .map(|def| {
                    let Statement::Def(n, _e) = def else {
                        unreachable!()
                    };
                    (
                        n.clone(),
                        if let Some(fn_name) = fn_name {
                            format!("{}for{}{}", fn_name.0, FOR_ID.load(Ordering::Relaxed), n)
                        } else {
                            format!("for{}{}", FOR_ID.load(Ordering::Relaxed), n)
                        },
                    )
                })
                .collect::<HashMap<String, String>>();
            let fn_name2 = if let Some(fn_name) = fn_name {
                (
                    &format!("{}for{}", fn_name.0, FOR_ID.load(Ordering::Relaxed)),
                    fn_name.1,
                    &Some(fn_name_pt3.clone()),
                )
            } else {
                (
                    &format!("for{}", FOR_ID.load(Ordering::Relaxed)),
                    &vec![],
                    &Some(fn_name_pt3.clone()),
                )
            };
            let mut additional = rest
                .iter()
                .map(|def| {
                    let Statement::Def(n, e) = def else {
                        unreachable!()
                    };
                    let n = ident_ify(&format!(
                        "{}for{}{}",
                        fn_name.map(|x| x.0.deref()).unwrap_or(""),
                        FOR_ID.load(Ordering::Relaxed),
                        n
                    ));
                    let content = format!("{}={}", n, tr((e, prep_defs), fn_name, exprs, ids));
                    ids.0 += 1;
                    let mut other = hm();
                    other.insert("hidden".to_string(), Value::String("true".to_string()));
                    DesmoExpr {
                        id: ids.0,
                        folder_id: ids.1,
                        content,
                        other,
                    }
                })
                .collect::<Vec<_>>();
            exprs.append(&mut additional);
            FOR_ID.fetch_add(1, Ordering::Relaxed);
            format!(
                "\\left({}\\operatorname{{for}}{}\\right)",
                tr((last, prep_defs), Some(fn_name2), exprs, ids),
                iters
            )
        }
        Expr::Abs(e) => format!("\\left|{}\\right|", tr((e, prep_defs), fn_name, exprs, ids)),
        Expr::Dot(Dot {
            struct_storage,
            x,
            y,
        }) => match struct_storage.storage.lock().unwrap().deref() {
            StructStorage::Unknown => {
                // point
                let replaced = x.replace("_", "");
                let replaced = if let Some((fn_name, params, rename_only)) = fn_name
                    && rename_only.clone().is_none_or(|x1| x1.contains_key(x))
                    && !params.iter().find(|(n, _)| n == x).is_some()
                {
                    format!("{fn_name}{replaced}")
                } else {
                    replaced
                };
                format!("{}.{}", ident_ify(&replaced), y)
            }
            StructStorage::OneVar(_v) => ident_ify(&ccase!(
                camel,
                format!("{}_{}", struct_storage.name.lock().unwrap(), y)
            )),
            StructStorage::ManyVars(vs) => {
                let v = vs[struct_storage.index.lock().unwrap()[y]].clone();
                ident_ify(&ccase!(camel, v))
            }
        },
        Expr::Struct(s_name, fields) => {
            let mut args = vec![];
            let i = STRUCT_ID.fetch_add(1, Ordering::Relaxed);
            for (n, v) in fields.iter() {
                let v = tr((v, prep_defs), fn_name, exprs, ids);
                let new = ident_ify(&ccase!(camel, format!("{s_name}{i}_{n}")));
                args.push(new.clone());

                exprs.push(DesmoExpr {
                    id: ids.0,
                    folder_id: ids.1,
                    content: format!("{}={}", new, v),
                    other: Default::default(),
                });
                ids.0 += 1;
            }
            args.join(",")
        }
        Expr::Action(acts) => acts
            .iter()
            .map(|(n, expr)| {
                if let Expr::Struct(_s_name, _fields) = expr {
                    todo!()
                } else {
                    let n = ident_ify(n);
                    let expr = tr((expr, prep_defs), fn_name, exprs, ids);
                    format!("{n}\\to {expr}")
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Expr::ListR(a, b) => {
            let a = tr((a, prep_defs), fn_name, exprs, ids);
            let b = tr((b, prep_defs), fn_name, exprs, ids);
            format!("\\left[{a}...{b}\\right]")
        }
        Expr::Index(n, l) => {
            let n = tr((n, prep_defs), fn_name, exprs, ids);
            let l = match l {
                Index::List(ls) => ls
                    .iter()
                    .map(|l| tr((l, prep_defs), fn_name, exprs, ids))
                    .collect::<Vec<_>>()
                    .join(" "),
                Index::Range(l1, l2) => format!(
                    "{}...{}",
                    tr((l1, prep_defs), fn_name, exprs, ids),
                    tr((l2, prep_defs), fn_name, exprs, ids)
                ),
            };
            format!("{n}\\left[{l}\\right]")
        }
        Expr::Switch { on, cases } => {
            let on = tr((on, prep_defs), fn_name, exprs, ids);
            let gen_cmp = |against: &SwitchCase| -> String {
                match against {
                    SwitchCase::Case { is, then } => {
                        let case = tr((is, prep_defs), fn_name, exprs, ids);
                        let Some((Statement::Expr(then_val), then_rest)) = then.split_last() else {
                            unreachable!()
                        };
                        let fn_name_pt3 = then_rest
                            .iter()
                            .map(|def| {
                                let Statement::Def(n, _e) = def else {
                                    unreachable!()
                                };
                                (
                                    n.clone(),
                                    if let Some(fn_name) = fn_name {
                                        format!(
                                            "{}switch{}{}",
                                            fn_name.0,
                                            FOR_ID.load(Ordering::Relaxed),
                                            n
                                        )
                                    } else {
                                        format!("switch{}{}", FOR_ID.load(Ordering::Relaxed), n)
                                    },
                                )
                            })
                            .collect::<HashMap<String, String>>();
                        let fn_name2 = if let Some(fn_name) = fn_name {
                            (
                                &format!("{}switch{}", fn_name.0, FOR_ID.load(Ordering::Relaxed)),
                                fn_name.1,
                                &Some(fn_name_pt3.clone()),
                            )
                        } else {
                            (
                                &format!("switch{}", FOR_ID.load(Ordering::Relaxed)),
                                &vec![],
                                &Some(fn_name_pt3.clone()),
                            )
                        };
                        let mut additional = then_rest
                            .iter()
                            .map(|def| {
                                let Statement::Def(n, e) = def else {
                                    unreachable!()
                                };
                                let n = ident_ify(&format!(
                                    "{}switch{}{}",
                                    fn_name.map(|x| x.0.deref()).unwrap_or(""),
                                    SWITCH_ID.load(Ordering::Relaxed),
                                    n
                                ));
                                let content =
                                    format!("{}={}", n, tr((e, prep_defs), fn_name, exprs, ids));
                                ids.0 += 1;
                                let mut other = hm();
                                other.insert(
                                    "hidden".to_string(),
                                    Value::String("true".to_string()),
                                );
                                DesmoExpr {
                                    id: ids.0,
                                    folder_id: ids.1,
                                    content,
                                    other,
                                }
                            })
                            .collect::<Vec<_>>();
                        exprs.append(&mut additional);
                        let then = tr((then_val, prep_defs), Some(fn_name2), exprs, ids);
                        format!("{on}={case}:{then}")
                    }
                    SwitchCase::Default { then } => {
                        let Some((Statement::Expr(then_val), then_rest)) = then.split_last() else {
                            unreachable!()
                        };

                        let fn_name_pt3 = then_rest
                            .iter()
                            .map(|def| {
                                let Statement::Def(n, _e) = def else {
                                    unreachable!()
                                };
                                (
                                    n.clone(),
                                    if let Some(fn_name) = fn_name {
                                        format!(
                                            "{}switch{}{}",
                                            fn_name.0,
                                            FOR_ID.load(Ordering::Relaxed),
                                            n
                                        )
                                    } else {
                                        format!("switch{}{}", FOR_ID.load(Ordering::Relaxed), n)
                                    },
                                )
                            })
                            .collect::<HashMap<String, String>>();
                        let fn_name2 = if let Some(fn_name) = fn_name {
                            (
                                &format!("{}switch{}", fn_name.0, FOR_ID.load(Ordering::Relaxed)),
                                fn_name.1,
                                &Some(fn_name_pt3.clone()),
                            )
                        } else {
                            (
                                &format!("switch{}", FOR_ID.load(Ordering::Relaxed)),
                                &vec![],
                                &Some(fn_name_pt3.clone()),
                            )
                        };
                        let mut additional = then_rest
                            .iter()
                            .map(|def| {
                                let Statement::Def(n, e) = def else {
                                    unreachable!()
                                };
                                let n = ident_ify(&format!(
                                    "{}switch{}{}",
                                    fn_name.map(|x| x.0.deref()).unwrap_or(""),
                                    SWITCH_ID.load(Ordering::Relaxed),
                                    n
                                ));
                                let content =
                                    format!("{}={}", n, tr((e, prep_defs), fn_name, exprs, ids));
                                ids.0 += 1;
                                let mut other = hm();
                                other.insert(
                                    "hidden".to_string(),
                                    Value::String("true".to_string()),
                                );
                                DesmoExpr {
                                    id: ids.0,
                                    folder_id: ids.1,
                                    content,
                                    other,
                                }
                            })
                            .collect::<Vec<_>>();
                        exprs.append(&mut additional);
                        tr((then_val, prep_defs), Some(fn_name2), exprs, ids)
                    }
                }
            };
            let cases = cases.iter().map(gen_cmp).collect::<Vec<_>>().join(",");
            SWITCH_ID.fetch_add(1, Ordering::Relaxed);

            format!("\\left\\{{{cases}\\right\\}}")
        }
        Expr::PrepVal(v) => {
            if let Some(def) = prep_defs.get(v) {
                match def {
                    Def::Err => "-1".to_owned(),
                    Def::Str(_) => "0".to_owned(),
                    Def::Num(n) => n.to_string(),
                    Def::Deffed => "1".to_owned(),
                }
            } else {
                "0".to_owned()
            }
        }
    }
}

fn hm<K, V>() -> HashMap<K, V> {
    HashMap::new()
}

fn ident_ify(name: &str) -> String {
    let replaced = name.replace('_', "");
    let (first, rest) = replaced.split_at(1);
    let rest = if rest.is_empty() {
        String::new()
    } else {
        format!("_{{{rest}}}")
    };
    format!("{first}{rest}")
}
