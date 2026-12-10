use crate::parse::{Dot, Elif, Expr, Statement, SwitchCase};
use crate::preprocess::Def;
use std::collections::{HashMap, HashSet};
use std::fmt::{Debug, Formatter};
use std::mem::discriminant;
use std::ops::Deref;
use std::sync::{Arc, LazyLock, Mutex};

pub static BUILTIN_FUNCS: LazyLock<HashMap<String, (Vec<ExprType>, ExprType, String)>> =
    LazyLock::new(|| {
        use ExprType::*;
        macro_rules! i {
        ($h:ident, $($n:expr, $($tys:expr)*, $ty:expr, $al:expr);*) => {
            $($h.insert($n.to_string(), (vec![$($tys),*], $ty, $al.to_string()));)*
        };
    }
        let mut h = HashMap::new();
        i! { h,
            "abs", Num, Num, "abs";
            "absl", NumList, NumList, "abs";
            "abspl", PointList, Num, "abs";
            "ceil", Num, Num, "ceil";
            "cos", Num, Num, "cos";
            "cosl", NumList, NumList, "cos";
            "count", NumList, Num, "count";
            "countp", PointList, Num, "count";
            "countp3", Point3List, Num, "count";
            "count", NumList, Num, "count";
            "distance", Point Point, Num, "distance";
            "floor", Num, Num, "floor";
            "hsv", Num Num Num, Conflict, "hsv";
            "hsvl1", NumList Num Num, Conflict, "hsv";
            "hsvl2", Num NumList Num, Conflict, "hsv";
            "hsvl3", Num Num NumList, Conflict, "hsv";
            "hsvl12", NumList NumList Num, Conflict, "hsv";
            "hsvl13", NumList Num NumList, Conflict, "hsv";
            "hsvl23", Num NumList NumList, Conflict, "hsv";
            "hsvl123", NumList NumList NumList, Conflict, "hsv";
            "log", Num Num, Num, "log";
            "logl1", NumList Num, NumList, "log";
            "logl2", Num NumList, NumList, "log";
            "logl", NumList NumList, NumList, "log";
            "max", NumList, Num, "max";
            "min", NumList, Num, "min";
            "mod", Num Num, Num, "mod";
            "modl", NumList Num, NumList, "mod";
            "modl2", Num NumList, NumList, "mod";
            "modll", NumList NumList, NumList, "mod";
            "polygon", PointList, Polygon, "polygon";
            "random", , Num, "random";
            "randomn", Num, NumList, "random";
            "round", Num, Num, "round";
            "sgn", Num, Num, "sgn";
            "sgnl", NumList, NumList, "sgn";
            "sign", Num, Num, "sgn";
            "signl", NumList, NumList, "sgn";
            "signum", Num, Num, "sgn";
            "signuml", NumList, NumList, "sgn";
            "total", NumList, Num, "total"
        }
        h
    });

pub static STRUCTS: LazyLock<Mutex<HashMap<String, HashMap<String, ExprType>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

macro_rules! naction {
    ($errs:expr; $expr:expr; $($v:expr),+) => {{
        if $($v == Et::Action ||)* false {
            $errs.push("Expression cannot be an action.".to_string());
            return Et::Conflict;
        }
        return $expr;
    }};
}

#[derive(Clone)]
pub enum ExprType {
    Conflict,

    Num,
    Action,
    Point,
    Point3,
    Polygon,

    NumList,
    PointList,
    Point3List,
    PolygonList,
    /// If there is exactly one type, it is transparent. If there is more than one type, and all
    /// types are non-list, than it is stored in a list. Otherwise, each element is stored in its
    /// own variable.
    Struct(StructTy),
    StructList(StructTy),
}

impl Debug for ExprType {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            match self {
                ExprType::Conflict => "Type Conflict".to_string(),
                ExprType::Num => "Num".to_string(),
                ExprType::Action => "Action".to_string(),
                ExprType::Point => "Point".to_string(),
                ExprType::Point3 => "Point3".to_string(),
                ExprType::Polygon => "Polygon".to_string(),
                ExprType::NumList => "L<Num>".to_string(),
                ExprType::PointList => "L<Point>".to_string(),
                ExprType::Point3List => "L<Point3>".to_string(),
                ExprType::PolygonList => "L<Polygon>".to_string(),
                ExprType::Struct(StructTy { name, .. }) => name.lock().unwrap().clone(),
                ExprType::StructList(StructTy { name, .. }) =>
                    format!("L<{}>", name.lock().unwrap()),
            }
        )
    }
}

impl PartialEq for ExprType {
    fn eq(&self, other: &Self) -> bool {
        discriminant(self) == discriminant(other)
    }
}

#[derive(Debug, PartialEq, Clone)]
pub enum StructStorage {
    Unknown,
    OneVar(String),
    // List(String),
    ManyVars(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct StructTy {
    pub(crate) name: Arc<Mutex<String>>,
    pub(crate) index: Arc<Mutex<HashMap<String, usize>>>,
    pub(crate) storage: Arc<Mutex<StructStorage>>,
}

impl PartialEq for StructTy {
    fn eq(&self, other: &Self) -> bool {
        self.name.lock().unwrap().deref() == other.name.lock().unwrap().deref()
            && self.storage.lock().unwrap().deref() == other.storage.lock().unwrap().deref()
    }
}

pub fn check(
    ast: Expr,
    defs: &HashMap<String, Def>,
    vars: &mut HashMap<String, ExprType>,
    funcs: &mut HashMap<String, (Vec<ExprType>, ExprType)>,
    errs: &mut Vec<String>,
) -> ExprType {
    use ExprType as Et;
    match ast {
        Expr::Num(_) => Et::Num,
        Expr::Neg(a) => {
            let a = check(*a, defs, vars, funcs, errs);
            match a {
                ExprType::Conflict => ExprType::Conflict,
                ExprType::Num => ExprType::Num,
                ExprType::Action => ExprType::Conflict,
                ExprType::Point => ExprType::Point,
                ExprType::Point3 => ExprType::Point3,
                ExprType::Polygon => ExprType::Conflict,
                ExprType::NumList => ExprType::NumList,
                ExprType::PointList => ExprType::PointList,
                ExprType::Point3List => ExprType::Point3List,
                ExprType::Struct(_) => ExprType::Conflict,
                ExprType::StructList(_) => ExprType::Conflict,
                ExprType::PolygonList => ExprType::Conflict,
            }
        }
        Expr::Add(a, b) => {
            let a = check(*a, defs, vars, funcs, errs);
            let b = check(*b, defs, vars, funcs, errs);
            if a == b && a == ExprType::Num {
                ExprType::Num
            } else if a == ExprType::NumList || b == ExprType::NumList {
                if a == ExprType::Point
                    || a == ExprType::PointList
                    || b == ExprType::Point
                    || b == ExprType::PointList
                {
                    ExprType::PointList
                } else {
                    ExprType::NumList
                }
            } else if (a == ExprType::Point && b == ExprType::Num)
                || (a == ExprType::Num && b == ExprType::Point)
                || (a == ExprType::Point && a == b)
            {
                ExprType::Point
            } else if (a == ExprType::PointList && b == ExprType::Point)
                || (a == ExprType::Point && b == ExprType::PointList)
            {
                ExprType::PointList
            } else {
                ExprType::Conflict
            }
        }
        Expr::Sub(a, b) => {
            let a = check(*a, defs, vars, funcs, errs);
            let b = check(*b, defs, vars, funcs, errs);
            if a == b && a == ExprType::Num {
                ExprType::Num
            } else if a == ExprType::NumList || b == ExprType::NumList {
                if a == ExprType::Point
                    || a == ExprType::PointList
                    || b == ExprType::Point
                    || b == ExprType::PointList
                {
                    ExprType::PointList
                } else {
                    ExprType::NumList
                }
            } else if (a == ExprType::Point && b == ExprType::Num)
                || (a == ExprType::Num && b == ExprType::Point)
                || (a == ExprType::Point && a == b)
            {
                ExprType::Point
            } else if (a == ExprType::PointList && b == ExprType::Point)
                || (a == ExprType::Point && b == ExprType::PointList)
            {
                ExprType::PointList
            } else {
                ExprType::Conflict
            }
        }
        Expr::Mul(a, b) => {
            let a = check(*a, defs, vars, funcs, errs);
            let b = check(*b, defs, vars, funcs, errs);
            if a == b && a == ExprType::Num {
                ExprType::Num
            } else if a == ExprType::NumList || b == ExprType::NumList {
                if a == ExprType::Point
                    || a == ExprType::PointList
                    || b == ExprType::Point
                    || b == ExprType::PointList
                {
                    ExprType::PointList
                } else {
                    ExprType::NumList
                }
            } else if (a == ExprType::Point && b == ExprType::Num)
                || (a == ExprType::Num && b == ExprType::Point)
                || (a == ExprType::Point && a == b)
            {
                ExprType::Point
            } else if (a == ExprType::PointList && b == ExprType::Point)
                || (a == ExprType::Point && b == ExprType::PointList)
            {
                ExprType::PointList
            } else {
                ExprType::Conflict
            }
        }
        Expr::Div(a, b) => {
            let a = check(*a, defs, vars, funcs, errs);
            let b = check(*b, defs, vars, funcs, errs);
            if a == b && a == ExprType::Num {
                ExprType::Num
            } else if a == ExprType::NumList || b == ExprType::NumList {
                if a == ExprType::Point
                    || a == ExprType::PointList
                    || b == ExprType::Point
                    || b == ExprType::PointList
                {
                    ExprType::PointList
                } else {
                    ExprType::NumList
                }
            } else if (a == ExprType::Point && b == ExprType::Num)
                || (a == ExprType::Num && b == ExprType::Point)
                || (a == ExprType::Point && a == b)
            {
                ExprType::Point
            } else if (a == ExprType::PointList && b == ExprType::Point)
                || (a == ExprType::Point && b == ExprType::PointList)
            {
                ExprType::PointList
            } else {
                ExprType::Conflict
            }
        }
        Expr::Exp(a, b) => {
            let a = check(*a, defs, vars, funcs, errs);
            let b = check(*b, defs, vars, funcs, errs);
            naction!(errs; if a == b { a } else { Et::Conflict }; a, b)
        }
        Expr::Var(v) => match (vars.get(&v), defs.get(&v)) {
            (None, None) => {
                errs.push(format!("Variable `{v}` does not exist"));
                Et::Conflict
            }
            (Some(v), None) => v.clone(),
            (None, Some(d)) => match d {
                Def::Err => {
                    errs.push(format!(
                        "Cannot use #DEFINE'd var `{v}` because it errored!"
                    ));
                    Et::Conflict
                }
                Def::Num(_) => Et::Num,
                Def::Str(_) => {
                    errs.push(format!(
                        "Cannot use #DEFINE'd var `{v}` because it is a string!"
                    ));
                    Et::Conflict
                }
                Def::Deffed => {
                    errs.push(format!(
                        "Cannot use #DEFINE'd var `{v}` because it doesn't have a value!"
                    ));
                    Et::Conflict
                }
                Def::List(_) => Et::NumList
            },
            (Some(_), Some(_)) => {
                errs.push(format!("Cannot use var `{v}` because it has been defined in the preprocessor and regular expressions!"));
                Et::Conflict
            }
        },
        Expr::If {
            cmp: _,
            body,
            elifs,
            elsee,
        } => {
            let body = check(*body, defs, vars, funcs, errs);
            let mut tys = vec![];
            for elif in elifs {
                let Elif { cmp: _, body } = elif;
                tys.push(check(*body, defs, vars, funcs, errs));
            }
            if let Some(elsee) = elsee {
                tys.push(check(*elsee, defs, vars, funcs, errs));
            }
            tys.push(body.clone());
            if tys.array_windows().all(|[a, b]| {
                a == b
                    || (*a == ExprType::NumList && *b == ExprType::Num)
                    || (*a == ExprType::Num && *b == ExprType::NumList)
            }) {
                body
            } else {
                errs.push("All `if` bodies must have the same type".to_string());
                Et::Conflict
            }
        }
        Expr::List(a) => {
            let mut tys = vec![];
            for x in a {
                tys.push(check(x, defs, vars, funcs, errs))
            }
            if tys
                .array_windows()
                .into_iter()
                .all(|[a, b]| a.clone() == b.clone() && a.clone() != Et::Action)
            {
                let ty = tys.first().unwrap_or(&Et::Num).clone();
                if ty == Et::NumList
                    || ty == Et::PointList
                    || ty == Et::Point3List
                    || matches!(ty, Et::StructList(..))
                {
                    errs.push("Cannot have a list in a list".to_string());
                    Et::Conflict
                } else {
                    match ty {
                        ExprType::Conflict => {
                            errs.push("Cannot have a type conflict in a list".to_string());
                            Et::Conflict
                        }
                        ExprType::Num => Et::NumList,
                        ExprType::Action => {
                            errs.push("Cannot have a list of actions in a list".to_string());
                            Et::Conflict
                        }
                        ExprType::Point => Et::PointList,
                        ExprType::Point3 => Et::Point3List,
                        ExprType::Polygon => Et::PolygonList,
                        ExprType::NumList => {
                            errs.push("Cannot have a list of numbers in a list".to_string());
                            Et::Conflict
                        }
                        ExprType::PointList => {
                            errs.push("Cannot have a list of points in a list".to_string());
                            Et::Conflict
                        }
                        ExprType::Point3List => {
                            errs.push("Cannot have a list of 3D points in a list".to_string());
                            Et::Conflict
                        }
                        ExprType::Struct(StructTy {
                            index,
                            storage,
                            name,
                        }) => Et::StructList(StructTy {
                            storage,
                            name,
                            index,
                        }),
                        ExprType::StructList(..) => {
                            errs.push("Cannot have a list of structs in a list".to_string());
                            Et::Conflict
                        }
                        ExprType::PolygonList => {
                            errs.push("Cannot have a list of polygons in a list".to_string());
                            Et::Conflict
                        }
                    }
                }
            } else {
                errs.push("All list elements must be of the same type".to_string());

                Et::Conflict
            }
        }
        Expr::Point(a, b) => {
            let a = check(*a, defs, vars, funcs, errs);
            let b = check(*b, defs, vars, funcs, errs);
            if a != b
                || a == Et::Action
                || b == Et::Action
                || a == Et::Point3List
                || b == Et::Point3List
                || a == Et::PointList
                || b == Et::PointList
                || a == Et::Point3
                || b == Et::Point3
                || a == Et::Point
                || b == Et::Point
            {
                errs.push("Cannot store a point in a point".to_string());
                Et::Conflict
            } else if a == Et::NumList {
                Et::PointList
            } else {
                Et::Point
            }
        }
        Expr::Point3(a, b, c) => {
            let a = check(*a, defs, vars, funcs, errs);
            let b = check(*b, defs, vars, funcs, errs);
            let c = check(*c, defs, vars, funcs, errs);
            if (a != b && a != c && b != c)
                || a == Et::Action
                || b == Et::Action
                || c == Et::Action
                || a == Et::Point3List
                || b == Et::Point3List
                || c == Et::Point3List
                || a == Et::PointList
                || b == Et::PointList
                || c == Et::PointList
                || a == Et::Point3
                || b == Et::Point3
                || c == Et::Point3
                || a == Et::Point
                || b == Et::Point
                || c == Et::Point
            {
                errs.push("Cannot store a point in a point".to_string());
                Et::Conflict
            } else if a == Et::NumList {
                Et::Point3List
            } else {
                Et::Point3
            }
        }
        Expr::Call(name, params_found) => {
            let (params, func) = funcs.get(&name).cloned().unwrap_or_else(|| {
                errs.push(format!("Function `{name}` not found"));
                (vec![], Et::Conflict)
            });
            if params.len() == params_found.len() {
                for (i, (par_found, par_real)) in params_found.into_iter().zip(params).enumerate() {
                    let par_found = check(par_found, defs, vars, funcs, errs);
                    if par_found != par_real {
                        errs.push(format!("Param {i} of function {name} should have type {par_real:?}, but has type {par_found:?}"));
                    }
                }
            } else {
                errs.push(format!(
                    "Call to function `{}` should have {} params, got {} params",
                    name,
                    params.len(),
                    params_found.len()
                ))
            }
            func
        }
        Expr::For { iters, body } => {
            let mut vars2 = vars.clone();
            for (ident, over) in iters {
                let over_ty = check(over, defs, vars, funcs, errs);
                let over_ty = match over_ty {
                    ExprType::Conflict => {
                        errs.push("Cannot iterate over a type conflict".to_string());
                        ExprType::Conflict
                    }
                    ExprType::Num
                    | ExprType::Action
                    | ExprType::Point
                    | ExprType::Point3
                    | ExprType::Polygon
                    | ExprType::Struct(_) => {
                        errs.push(format!("Cannot iterate over type `{over_ty:?}`"));
                        ExprType::Conflict
                    }
                    ExprType::NumList => ExprType::Num,
                    ExprType::PointList => ExprType::Point,
                    ExprType::Point3List => ExprType::Point3,
                    ExprType::StructList(s) => ExprType::Struct(s),
                    ExprType::PolygonList => ExprType::Polygon,
                };
                vars2.insert(ident, over_ty);
            }
            let (rest, last) = body.split_at(body.len() - 1);
            for x in rest {
                let Statement::Def(n, e) = x else {
                    unreachable!()
                };
                let typed = check(e.clone(), defs, &mut vars2, funcs, errs);
                vars2.insert(n.clone(), typed);
            }
            let Statement::Expr(last) = last[0].clone() else {
                unreachable!()
            };
            match check(last, defs, &mut vars2, funcs, errs) {
                ExprType::Conflict => ExprType::Conflict,
                ExprType::Num => ExprType::NumList,
                ExprType::Action => ExprType::Conflict,
                ExprType::Point => ExprType::PointList,
                ExprType::Point3 => ExprType::Point3List,
                ExprType::Polygon => ExprType::PolygonList,
                ExprType::Struct(s) => ExprType::StructList(s),
                ExprType::Point3List
                | ExprType::NumList
                | ExprType::PointList
                | ExprType::PolygonList
                | ExprType::StructList(_) => {
                    errs.push("Cannot store a list in a list".to_string());
                    ExprType::Conflict
                }
            }
        }
        Expr::Abs(e) => {
            let inner_ty = check(*e, defs, vars, funcs, errs);
            match inner_ty {
                ExprType::Conflict => ExprType::Conflict,
                ExprType::Num => ExprType::Num,
                ExprType::Action => ExprType::Conflict,
                ExprType::Point => ExprType::Num,
                ExprType::Point3 => ExprType::Num,
                ExprType::Polygon => ExprType::Conflict,
                ExprType::NumList => ExprType::NumList,
                ExprType::PointList => ExprType::NumList,
                ExprType::Point3List => ExprType::NumList,
                ExprType::Struct(_) => ExprType::Conflict,
                ExprType::StructList(_) => ExprType::Conflict,
                ExprType::PolygonList => ExprType::Conflict,
            }
        }
        Expr::Dot(Dot {
            struct_storage,
            x,
            y,
        }) => {
            if let ExprType::Point = vars[&x].clone() {
                if y == "x" || y == "y" {
                    ExprType::Num
                } else {
                    errs.push("Only `x` and `y` may be used as fields of a point".to_string());
                    ExprType::Conflict
                }
            } else {
                let ExprType::Struct(x_ty) = vars[&x].clone() else {
                    unreachable!()
                };
                let x_ty_name = x_ty.name.lock().unwrap().clone();
                if let Some(ty) = STRUCTS.lock().unwrap().deref()[&x_ty_name].get(&y) {
                    *struct_storage.storage.lock().unwrap() = x_ty.storage.lock().unwrap().clone();
                    *struct_storage.name.lock().unwrap() = x_ty_name;
                    *struct_storage.index.lock().unwrap() = x_ty.index.lock().unwrap().clone();
                    ty.clone()
                } else {
                    errs.push(format!(
                        "Struct `{}` (named `{}`) has no field `{}`",
                        struct_storage.name.lock().unwrap(),
                        x,
                        y
                    ));
                    ExprType::Conflict
                }
            }
        }
        Expr::Struct(s_name, fields) => {
            if let Some(struc) = STRUCTS.lock().unwrap().get(&s_name) {
                let actual = struc.keys().collect::<HashSet<_>>();
                let found = fields
                    .iter()
                    .cloned()
                    .unzip::<String, Expr, HashSet<String>, Vec<Expr>>()
                    .0;
                let found = found.iter().by_ref().collect::<HashSet<&String>>();
                let diff = actual
                    .symmetric_difference(&found)
                    .cloned()
                    .cloned()
                    .collect::<Vec<_>>();
                if !diff.is_empty() {
                    let diff = diff.join("`, `");
                    errs.push(format!("Struct missing fields `{diff}`"));
                    ExprType::Conflict
                } else {
                    let (storage, index) = if found.len() == 1 {
                        // Fill this in `::transpile::tr`
                        (StructStorage::OneVar("".to_string()), HashMap::new())
                    } else {
                        // Fill this in `::transpile::tr`
                        (StructStorage::ManyVars(vec![]), HashMap::new())
                    };
                    ExprType::Struct(StructTy {
                        name: Arc::new(Mutex::new(s_name)),
                        index: Arc::new(Mutex::new(index)),
                        storage: Arc::new(Mutex::new(storage)),
                    })
                }
            } else {
                errs.push(format!("Struct `{s_name}` does not exist"));
                ExprType::Conflict
            }
        }
        Expr::Action(acts) => {
            // Desmos doesn't actually require that actions maintain type, but it'll simplify
            // things a lot for me.
            let mut it = ExprType::Action;
            for act in acts {
                if let Some(var_ty) = vars.get(&act.0).cloned() {
                    let typed = check(act.1.clone(), defs, vars, funcs, errs);
                    if !(typed == ExprType::Num && var_ty == ExprType::NumList)
                        && !(typed == ExprType::NumList && var_ty == ExprType::Num)
                    {
                        if typed != var_ty {
                            errs.push(format!(
                                "Action on `{}` expected ty `{:?}`, got ty `{:?}`",
                                act.0, var_ty, typed
                            ));
                            it = ExprType::Conflict;
                        }
                        if typed == ExprType::Action {
                            errs.push("Cannot act on an action".to_string())
                        }
                    }
                } else {
                    errs.push(format!("Cannot act on nonexistent variable `{}`", act.0))
                }
            }
            it
        }
        Expr::ListR(a, b) => {
            let a_ty = check(*a, defs, vars, funcs, errs);
            let b_ty = check(*b, defs, vars, funcs, errs);
            if a_ty == ExprType::Num && b_ty == ExprType::Num {
                ExprType::NumList
            } else {
                errs.push("Can only have a range of two numbers".to_string());
                ExprType::Conflict
            }
        }
        Expr::Index(n, _) => {
            let n_ty = check(*n, defs, vars, funcs, errs);
            match n_ty {
                ExprType::Conflict => ExprType::Conflict,
                ExprType::Num
                | ExprType::Action
                | ExprType::Point
                | ExprType::Point3
                | ExprType::Polygon
                | ExprType::Struct(_) => {
                    errs.push("Cannot index into non-list".to_string());
                    ExprType::Conflict
                }
                ExprType::NumList => ExprType::Num,
                ExprType::PointList => ExprType::Point,
                ExprType::Point3List => ExprType::Point3,
                ExprType::StructList(s) => ExprType::Struct(s),
                ExprType::PolygonList => ExprType::Polygon,
            }
        }
        Expr::Switch { on, cases } => {
            let mut on_ty = check(*on, defs, vars, funcs, errs);
            let mut ret_ty: Option<ExprType> = None;
            for case in cases {
                if let SwitchCase::Default { then } = case {
                    let Statement::Expr(then) = then.last().unwrap() else {
                        unreachable!()
                    };
                    let case_ret_ty = check(then.clone(), defs, vars, funcs, errs);
                    ret_ty = if ret_ty.is_none_or(|x| x == case_ret_ty) {
                        Some(case_ret_ty)
                    } else {
                        errs.push("Case must return the same type on all branches".to_string());
                        Some(ExprType::Conflict)
                    };
                } else {
                    let SwitchCase::Case { is, then } = case else {
                        unreachable!()
                    };
                    let case_on_ty = check(is, defs, vars, funcs, errs);
                    on_ty = if on_ty == case_on_ty {
                        on_ty
                    } else {
                        errs.push(format!(
                            "Case type {case_on_ty:?} does not match expected type of {on_ty:?}"
                        ));
                        ExprType::Conflict
                    };
                    let Statement::Expr(then) = then.last().unwrap() else {
                        unreachable!()
                    };
                    // Surely this clone will be optimized away, right?
                    let case_ret_ty = check(then.clone(), defs, vars, funcs, errs);
                    ret_ty = if ret_ty.is_none_or(|x| x == case_ret_ty) {
                        Some(case_ret_ty)
                    } else {
                        errs.push("Case must return the same type on all branches".to_string());
                        Some(ExprType::Conflict)
                    }
                }
            }
            ret_ty.unwrap_or(ExprType::Conflict)
        }
        Expr::PrepVal(_) => ExprType::Num,
    }
}
