//! Ce que l'optimiseur a le droit de faire (D-019) : des questions posées à l'arbre, sans rien émettre. C'est
//! `codegen` qui s'en sert, et seulement quand l'optimisation est demandée.

use crate::ast::{Expr, Function, Item, Module, Stmt};
use crate::check::builtin;

/// Le corps d'une fonction que l'on peut recopier à chaque appel : un seul `return e;`, où `e` n'appelle aucune
/// fonction du programme. `main` n'est jamais recopiée : c'est elle qu'on exécute.
///
/// « Aucune fonction du programme » borne la taille du code : une fonction recopiée n'en recopie jamais une autre.
/// Les prédéfinies (`sense`, `rand`…) sont permises : elles restent à leur place dans `e`.
pub(crate) fn inlinable(function: &Function) -> Option<&Expr> {
    match function.body.as_slice() {
        [
            Stmt::Return {
                value: Some(body), ..
            },
        ] if function.name != "main" && !any(body, &|expr| is_user_call(expr)) => Some(body),
        _ => None,
    }
}

/// Vrai si une fonction du module appelle `name`.
pub(crate) fn is_called(module: &Module, name: &str) -> bool {
    let calls_it = |expr: &Expr| matches!(expr, Expr::Call { name: callee, .. } if callee == name);
    module.items.iter().any(|item| match item {
        Item::Function(function) => function
            .body
            .iter()
            .any(|stmt| any_in_stmt(stmt, &calls_it)),
        Item::Const { .. } => false,
    })
}

fn is_user_call(expr: &Expr) -> bool {
    matches!(expr, Expr::Call { name, .. } if builtin(name).is_none())
}

/// Vrai si `expr` ou l'une de ses sous-expressions vérifie `test`.
fn any(expr: &Expr, test: &impl Fn(&Expr) -> bool) -> bool {
    test(expr)
        || match expr {
            Expr::Int(..) | Expr::Var(..) => false,
            Expr::Unary { expr, .. } => any(expr, test),
            Expr::Binary { lhs, rhs, .. } => any(lhs, test) || any(rhs, test),
            Expr::Call { args, .. } => args.iter().any(|arg| any(arg, test)),
            Expr::MemLoad { addr, .. } => any(addr, test),
        }
}

fn any_in_stmt(stmt: &Stmt, test: &impl Fn(&Expr) -> bool) -> bool {
    let block = |body: &[Stmt]| body.iter().any(|stmt| any_in_stmt(stmt, test));
    match stmt {
        Stmt::Let { value, .. } | Stmt::Assign { value, .. } => any(value, test),
        Stmt::MemStore { addr, value, .. } => any(addr, test) || any(value, test),
        Stmt::If {
            cond,
            then,
            otherwise,
            ..
        } => any(cond, test) || block(then) || otherwise.as_deref().is_some_and(block),
        Stmt::While { cond, body, .. } => any(cond, test) || block(body),
        Stmt::Return { value, .. } => value.as_ref().is_some_and(|value| any(value, test)),
        Stmt::Halt { .. } => false,
        Stmt::Expr { expr, .. } => any(expr, test),
    }
}
