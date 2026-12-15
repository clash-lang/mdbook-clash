use crate::blocks::{TraceAttributes};
use std::path::{Path, PathBuf};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub(crate) struct DocTest {
    pub transcript: String,
    pub line_offset: usize,
}


pub(crate) fn split_doctests(code: &str) -> (&str, Vec<DocTest>) {
    fn _split_doctests(code: &str, line_offset: usize, skip_first: bool) -> (&str, Vec<DocTest>) {
        let mut offset = 0;

        for (line_index, line) in code.split_inclusive('\n').enumerate() {
            let trimmed = line.trim_start();
            if (line_index!=0 || !skip_first) && (trimmed.starts_with(">>>") || trimmed.starts_with("prop>")) {
                let (test,mut tests) = _split_doctests(&code[offset..],line_offset+line_index,true);
                tests.insert(0,DocTest{transcript: test.to_string(), line_offset: line_offset+line_index+1});
                return (code[..offset].trim_end_matches('\n'), tests);
            }
            offset += line.len();
        }
        (code.trim_end_matches('\n'), vec![])
    }

    _split_doctests(code,0,false)
}

pub(crate) fn trace_code(signals: &[String], attr: &TraceAttributes) -> String {
    let unwrapped_signals: String = signals.iter().map(|signal_name| format!("  let {signal_name}_unwrapped__ = exposeClockResetEnable {signal_name} systemClockGen systemResetGen enableGen\n")).collect();
    let bundle_with_comma: String = signals
        .iter()
        .map(|signal_name| {
            format!(
                "Clash.Shockwaves.traceSignal \"{signal_name}\" {signal_name}_unwrapped__, "
            )
        })
        .collect();
    let bundle = bundle_with_comma.trim_end_matches(", ");
    let bundle_names_with_comma: String = signals
        .iter()
        .map(|signal_name| format!("\"{signal_name}\", "))
        .collect();
    let bundle_names = bundle_names_with_comma.trim_end_matches(", ");
    
    let cycle_start = attr.cycle_start;
    let cycle_end = attr.cycle_end;

    format!(
        r#"
trace_main :: IO ()
trace_main = do
{unwrapped_signals}
  vcddata <- Clash.Shockwaves.dumpVCD ({cycle_start}, {cycle_end}) (bundle ({bundle})) [ {bundle_names} ]
  case vcddata of
    Left msg -> error msg
    Right (vcd, meta) -> do
      Data.Text.IO.writeFile         "waveform.vcd"  vcd
      Clash.Shockwaves.writeFileJSON "waveform.json" meta
"#
    )
}


pub(crate) fn module_name(source: &str) -> String {
    source
        .lines()
        .map(str::trim_start)
        .find_map(|line| {
            let declaration = line.strip_prefix("module ")?.trim_start();
            let name = declaration
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '.')
                .collect::<String>();
            (!name.is_empty()).then_some(name)
        })
        .unwrap_or_else(|| "Main".to_string())
}

pub(crate) fn module_path(directory: &Path, module: &str) -> PathBuf {
    let mut path = directory.to_path_buf();
    for component in module.split('.') {
        path.push(component);
    }
    path.set_extension("hs");
    path
}

pub(crate) fn listing(anchor: &str, title: &str, source: &str) -> String {
    let title = title
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");
    let fenced_code = code(source);
    format!(
        "\n<a id=\"{anchor}\"></a>\n\n### Code listing <code>{title}</code>\n{fenced_code}"
    )
}

pub(crate) fn code(source: &str) -> String {
    let longest = source.chars().fold((0, 0), |(longest, current), ch| {
        let current = if ch == '`' { current + 1 } else { 0 };
        (longest.max(current), current)
    });
    let fence = "`".repeat(longest.0.max(2) + 1);
    let source = source.trim_end();
    format!(
        "\n{fence}haskell\n{source}\n{fence}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_doctest_document_from_definitions() {
        let section =
            doctest("double x = x + x\n\n>>> :{\nlet value = double 21\n:}\n>>> value\n42\n");
        assert_eq!(section.definitions, "double x = x + x");
        assert_eq!(
            section.transcript,
            ">>> :{\nlet value = double 21\n:}\n>>> value\n42\n"
        );
        assert_eq!(section.line_offset, 3);
    }

    #[test]
    fn recognizes_property_documents() {
        let section = doctest("identity x = x\n\nprop> identity x == x\n");
        assert_eq!(section.definitions, "identity x = x");
        assert_eq!(section.transcript, "prop> identity x == x\n");
    }

    #[test]
    fn finds_module_name() {
        assert_eq!(
            module_name("{-# LANGUAGE TypeApplications #-}\nmodule Example.Counter where\n"),
            "Example.Counter"
        );
        assert_eq!(module_name("value = 1\n"), "Main");
    }
}
