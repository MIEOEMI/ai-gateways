//! Python bindings for `deepseek_thinking.py`: generated from the signatures in `port.rs` by rust-anything.
//! Regenerate with `rust-anything refresh` after changing them.

#![allow(clippy::too_many_arguments)]
// Without the module (a front door links the crate as a plain library) nothing calls these.
#![cfg_attr(not(feature = "python-module"), allow(dead_code, unused_imports))]

use pyo3::prelude::*;

pub mod js;
pub mod port;
pub mod pyconv;
pub mod pynum;

#[allow(unused_imports)]
use pynum::Num;

fn error(message: String) -> PyErr {
    use pyo3::exceptions as e;
    const ORIGINAL_PACKAGES: &[&str] = &["deepseek_thinking"];
    /// `Err("Kind: text")` for a `Kind` the match below does not know: a built-in exception's name or
    /// `package.module.Class`, called with the text. None when it names no `Exception` subclass or the
    /// class cannot be made from the text alone (its constructor takes more arguments).
    fn named_error(kind: &str, text: &str) -> Option<PyErr> {
        Python::attach(|py| {
            // Each dotted part must be a Python identifier, by Python's own rules (`str.isidentifier`).
            let identifier = |part: &str| {
                pyo3::types::PyString::new(py, part)
                    .call_method0("isidentifier")
                    .and_then(|ok| ok.extract::<bool>())
                    .unwrap_or(false)
            };
            if !kind.split('.').all(identifier) {
                return None;
            }
            let (module, name) = kind.rsplit_once('.').unwrap_or(("builtins", kind));
            let target_mod = if module == "builtins" {
                py.import("builtins").ok()?.into_any()
            } else {
                let sys_modules = py.import("sys").ok()?.getattr("modules").ok()?;
                let top = module.split('.').next().unwrap_or(module);
                match sys_modules.get_item(module) {
                    Ok(loaded) => loaded,
                    Err(_) if ORIGINAL_PACKAGES.contains(&top) => {
                        py.import(module).ok()?.into_any()
                    }
                    Err(_) => return None,
                }
            };
            let class = target_mod.getattr(name).ok()?;
            let class = class.cast_into::<pyo3::types::PyType>().ok()?;
            if !class
                .is_subclass_of::<pyo3::exceptions::PyException>()
                .ok()?
            {
                return None;
            }
            let value = class.call1((text,)).ok()?;
            if !value.is_instance(&class).ok()? {
                return None;
            }
            Some(PyErr::from_value(value))
        })
    }
    let (kind, text) = message.split_once(": ").unwrap_or(("", message.as_str()));
    let text = text.to_string();
    match kind {
        "TypeError" => e::PyTypeError::new_err(text),
        "KeyError" => e::PyKeyError::new_err(text),
        "IndexError" => e::PyIndexError::new_err(text),
        "OverflowError" => e::PyOverflowError::new_err(text),
        "ZeroDivisionError" => e::PyZeroDivisionError::new_err(text),
        "AttributeError" => e::PyAttributeError::new_err(text),
        "RuntimeError" => e::PyRuntimeError::new_err(text),
        "NotImplementedError" => e::PyNotImplementedError::new_err(text),
        "LookupError" => e::PyLookupError::new_err(text),
        "ArithmeticError" => e::PyArithmeticError::new_err(text),
        "UnicodeError" => e::PyUnicodeError::new_err(text),
        "ValueError" => e::PyValueError::new_err(text),
        _ => named_error(kind, &text).unwrap_or_else(|| e::PyValueError::new_err(message)),
    }
}

fn is_deepseek_model_inner(model: Bound<'_, PyAny>) -> Result<bool, String> {
    let model: serde_json::Value = crate::pyconv::FromPy::from_py(&model)?;
    let out = port::is_deepseek_model(model)?;
    Ok(out)
}

/// `is_deepseek_model`.
#[pyfunction]
#[pyo3(name = "is_deepseek_model", signature = (model))]
fn is_deepseek_model(model: Bound<'_, PyAny>) -> PyResult<bool> {
    is_deepseek_model_inner(model).map_err(error)
}

fn inject_thinking_inner(py: Python<'_>, body: Bound<'_, PyAny>) -> Result<Py<PyAny>, String> {
    let mut body: serde_json::Value = crate::pyconv::FromPy::from_py(&body)?;
    let (ret, failure): (Py<PyAny>, Option<String>) = match port::inject_thinking(&mut body) {
        Ok(out) => (
            crate::pyconv::ToPy::to_py(&out, py).map_err(|e| e.to_string())?,
            None,
        ),
        Err(e) => (py.None(), Some(e)),
    };
    let after: Vec<Py<PyAny>> =
        vec![crate::pyconv::ToPy::to_py(&body, py).map_err(|e| e.to_string())?];
    let exception: Py<PyAny> = match failure {
        Some(e) => error(e).into_value(py).into_any(),
        None => py.None(),
    };
    let items = [
        ret,
        pyo3::types::PyList::new(py, after)
            .map_err(|e| e.to_string())?
            .into_any()
            .unbind(),
        pyo3::types::PyString::new(py, "").into_any().unbind(),
        exception,
    ];
    pyo3::types::PyTuple::new(py, items)
        .map(|t| t.into_any().unbind())
        .map_err(|e| e.to_string())
}

/// `inject_thinking`.
#[pyfunction]
#[pyo3(name = "inject_thinking", signature = (body))]
fn inject_thinking(py: Python<'_>, body: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    inject_thinking_inner(py, body).map_err(error)
}

fn is_thinking_enabled_inner(body: Bound<'_, PyAny>) -> Result<bool, String> {
    let body: serde_json::Value = crate::pyconv::FromPy::from_py(&body)?;
    let out = port::is_thinking_enabled(body)?;
    Ok(out)
}

/// `is_thinking_enabled`.
#[pyfunction]
#[pyo3(name = "is_thinking_enabled", signature = (body))]
fn is_thinking_enabled(body: Bound<'_, PyAny>) -> PyResult<bool> {
    is_thinking_enabled_inner(body).map_err(error)
}

fn backfill_reasoning_content_inner(body: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let body: serde_json::Value = crate::pyconv::FromPy::from_py(&body)?;
    let out = port::backfill_reasoning_content(body)?;
    Ok(out)
}

/// `backfill_reasoning_content`.
#[pyfunction]
#[pyo3(name = "backfill_reasoning_content", signature = (body))]
fn backfill_reasoning_content(py: Python<'_>, body: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    backfill_reasoning_content_inner(body)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

#[cfg(feature = "python-module")]
#[pymodule]
#[pyo3(name = "_native")]
fn native_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(is_deepseek_model, m)?)?;
    m.add_function(wrap_pyfunction!(inject_thinking, m)?)?;
    m.add_function(wrap_pyfunction!(is_thinking_enabled, m)?)?;
    m.add_function(wrap_pyfunction!(backfill_reasoning_content, m)?)?;
    Ok(())
}
