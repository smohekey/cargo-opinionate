use std::{
	collections::BTreeMap,
	env,
	io::{IsTerminal, Write},
	ops::Range,
	path::{Path, PathBuf},
};

use annotate_snippets::{AnnotationKind, Group, Level as Severity, Patch, Renderer, Snippet};
use opinionate::{Config, Diagnostic, Error, Findings, Level, Safety, Span};
use serde_json::{Value, json};

use super::{MessageFormat, Sources};

/// Where diagnostics, errors and summaries go, and in what form: rustc-style text on stderr, or
/// rustc's diagnostic JSON on stdout (errors and summaries stay text, on stderr).
pub(crate) struct Output {
	format: MessageFormat,
	/// For text on stderr: styled when stderr is a terminal and `NO_COLOR` isn't set.
	renderer: Renderer,
	cwd: PathBuf,
	sources: Sources,
}

impl Output {
	pub(crate) fn new(format: MessageFormat) -> Self {
		let styled = std::io::stderr().is_terminal() && env::var_os("NO_COLOR").is_none();
		Self {
			format,
			renderer: if styled {
				Renderer::styled()
			} else {
				Renderer::plain()
			},
			cwd: env::current_dir().unwrap_or_default(),
			sources: Sources::default(),
		}
	}

	/// Write every diagnostic, then a warning for each exception that matched nothing.
	pub(crate) fn findings(&mut self, findings: &Findings, config: &Config) {
		for diagnostic in &findings.diagnostics {
			self.diagnostic(diagnostic);
		}
		if let Some(path) = config.path() {
			for exception in &findings.unmatched {
				let diagnostic = Diagnostic::new(format!(
					"the exception to `{}` for `{}` matched nothing",
					exception.rule, exception.package
				))
				.at(exception.span.clone().map(|span| Span::new(path, span)))
				.note(format!("its reason: {}", exception.reason))
				.help("remove it if it's no longer needed");
				self.diagnostic(&diagnostic);
			}
		}
	}

	/// Write a summary of `findings`, in text mode, if there's anything to sum up.
	pub(crate) fn summary(&mut self, findings: &Findings) {
		if self.format != MessageFormat::Human {
			return;
		}
		let (errors, warnings) = (findings.count(Level::Deny), findings.count(Level::Warn));
		if errors + warnings == 0 {
			return;
		}
		let fixes = |safety: Safety| {
			findings
				.diagnostics
				.iter()
				.filter(|diagnostic| {
					diagnostic
						.fix
						.as_ref()
						.is_some_and(|fix| fix.safety == safety)
				})
				.count()
		};
		let mut counts = Vec::new();
		if errors > 0 {
			counts.push(plural(errors, "error"));
		}
		if warnings > 0 {
			counts.push(plural(warnings, "warning"));
		}
		let mut text = counts.join(" and ");
		let (safe, unsafe_) = (fixes(Safety::Safe), fixes(Safety::Unsafe));
		if safe > 0 {
			text.push_str(&format!("; `cargo opinionate fix` can fix {safe}"));
			if unsafe_ > 0 {
				text.push_str(&format!(", and {unsafe_} more with `--unsafe-fixes`"));
			}
		} else if unsafe_ > 0 {
			text.push_str(&format!(
				"; `cargo opinionate fix --unsafe-fixes` can fix {unsafe_}"
			));
		}
		let severity = if errors > 0 {
			Severity::ERROR
		} else {
			Severity::WARNING
		};
		let rendered = self
			.renderer
			.render(&[Group::with_title(severity.primary_title(text.as_str()))]);
		eprintln!("{rendered}");
	}

	/// Say which files `fix` changed, as cargo does.
	pub(crate) fn fixed(&mut self, counts: &BTreeMap<PathBuf, usize>) {
		for (file, count) in counts {
			eprintln!(
				"{:>12} {} ({})",
				"Fixed",
				self.display(file),
				plural(*count, "fix")
			);
		}
	}

	/// Write a load error: a bad manifest or config, or no workspace.
	pub(crate) fn error(&mut self, error: &Error) {
		match error {
			Error::Invalid {
				path,
				span,
				message,
			} => {
				let path = path.clone();
				let span = span.clone();
				self.failure_at(message, span.map(|span| Span::new(path, span)), &[]);
			}
			other => {
				let mut notes = Vec::new();
				let mut source = std::error::Error::source(other);
				while let Some(cause) = source {
					notes.push(cause.to_string());
					source = cause.source();
				}
				self.failure_at(&other.to_string(), None, &notes);
			}
		}
	}

	/// Write an error that stops the command, with notes under it.
	pub(crate) fn failure(&mut self, message: &str, notes: &[String]) {
		self.failure_at(message, None, notes);
	}

	/// Write a warning that doesn't stop the command, such as one git prints while it reads the
	/// status. It's text on stderr in either format, as errors are.
	pub(crate) fn warning(&mut self, message: &str) {
		let rendered = self
			.renderer
			.render(&[Group::with_title(Severity::WARNING.primary_title(message))]);
		eprintln!("{rendered}");
	}

	fn failure_at(&mut self, message: &str, span: Option<Span>, notes: &[String]) {
		let display = span.as_ref().map(|span| self.display(&span.file));
		let text = span
			.as_ref()
			.map(|span| self.sources.text(&span.file).to_owned());
		let title = Severity::ERROR.primary_title(message);
		let mut group = match (&span, &display, &text) {
			(Some(span), Some(display), Some(text)) => title.element(
				Snippet::source(text.as_str())
					.path(display.as_str())
					.annotation(AnnotationKind::Primary.span(clamp(span.range.clone(), text))),
			),
			_ => Group::with_title(title),
		};
		for note in notes {
			group = group.element(Severity::NOTE.message(note.as_str()));
		}
		let rendered = self.renderer.render(&[group]);
		eprintln!("{rendered}");
	}

	fn diagnostic(&mut self, diagnostic: &Diagnostic) {
		match self.format {
			MessageFormat::Human => {
				let rendered = self.render(diagnostic, false);
				eprintln!("{rendered}\n");
			}
			MessageFormat::Json => {
				let rendered = self.render(diagnostic, true);
				let message = self.json(diagnostic, rendered);
				let mut stdout = std::io::stdout().lock();
				// A closed stdout (a consumer that stopped reading) isn't worth failing over.
				let _ = writeln!(stdout, "{message}");
			}
		}
	}

	/// The diagnostic as rustc-style text; plain, without styling, when `plain`.
	fn render(&mut self, diagnostic: &Diagnostic, plain: bool) -> String {
		let file =
			|output: &mut Self, path: &Path| (output.display(path), output.sources.text(path).to_owned());
		let primary = diagnostic
			.span
			.as_ref()
			.map(|span| (file(self, &span.file), span));
		let labels: Vec<_> = diagnostic
			.labels
			.iter()
			.map(|label| (file(self, &label.span.file), label))
			.collect();
		let patches: Vec<_> = diagnostic
			.fix
			.iter()
			.flat_map(|fix| &fix.edits)
			.map(|edit| {
				let (display, text) = file(self, &edit.file);
				let (range, replacement) =
					shown(clamp(edit.range.clone(), &text), &edit.replacement, &text);
				(display, text, range, replacement)
			})
			.collect();

		let severity = match diagnostic.level {
			Level::Deny => Severity::ERROR,
			_ => Severity::WARNING,
		};
		let mut title = severity.primary_title(diagnostic.message.as_str());
		if !diagnostic.rule.is_empty() {
			title = title.id(diagnostic.rule.as_str());
		}
		let mut group = match &primary {
			Some(((display, text), span)) => {
				let mut snippet = Snippet::source(text.as_str())
					.path(display.as_str())
					.annotation(AnnotationKind::Primary.span(clamp(span.range.clone(), text)));
				for ((_, _), label) in labels
					.iter()
					.filter(|(_, label)| label.span.file == span.file)
				{
					snippet = snippet.annotation(
						AnnotationKind::Context
							.span(clamp(label.span.range.clone(), text))
							.label(label.message.as_str()),
					);
				}
				title.element(snippet)
			}
			None => Group::with_title(title),
		};
		let primary_file = diagnostic.span.as_ref().map(|span| &span.file);
		for ((display, text), label) in labels
			.iter()
			.filter(|(_, label)| Some(&label.span.file) != primary_file)
		{
			group = group.element(
				Snippet::source(text.as_str())
					.path(display.as_str())
					.annotation(
						AnnotationKind::Context
							.span(clamp(label.span.range.clone(), text))
							.label(label.message.as_str()),
					),
			);
		}
		for note in &diagnostic.notes {
			group = group.element(Severity::NOTE.message(note.as_str()));
		}
		for help in &diagnostic.help {
			group = group.element(Severity::HELP.message(help.as_str()));
		}
		let mut report = vec![group];
		let hint = diagnostic.fix.as_ref().map(|fix| match fix.safety {
			Safety::Safe => fix.message.clone(),
			Safety::Unsafe => format!(
				"{} (an unsafe fix: `cargo opinionate fix --unsafe-fixes` applies it)",
				fix.message
			),
		});
		if let Some(hint) = &hint {
			let mut fix = Group::with_title(Severity::HELP.secondary_title(hint.as_str()));
			for (display, text, range, replacement) in &patches {
				fix = fix.element(
					Snippet::source(text.as_str())
						.path(display.as_str())
						.patch(Patch::new(range.clone(), replacement.as_str())),
				);
			}
			report.push(fix);
		}
		let renderer = if plain {
			&Renderer::plain()
		} else {
			&self.renderer
		};
		renderer.render(&report)
	}

	/// The diagnostic as a rustc JSON diagnostic, with `rendered` as its text form.
	fn json(&mut self, diagnostic: &Diagnostic, rendered: String) -> Value {
		let mut spans = Vec::new();
		if let Some(span) = &diagnostic.span {
			spans.push(self.json_span(&span.file, span.range.clone(), true, None, None));
		}
		for label in &diagnostic.labels {
			spans.push(self.json_span(
				&label.span.file,
				label.span.range.clone(),
				false,
				Some(&label.message),
				None,
			));
		}
		let child = |level: &str, message: &str, spans: Vec<Value>| {
			json!({
				"message": message,
				"code": null,
				"level": level,
				"spans": spans,
				"children": [],
				"rendered": null,
			})
		};
		let mut children: Vec<Value> = Vec::new();
		children.extend(
			diagnostic
				.notes
				.iter()
				.map(|note| child("note", note, Vec::new())),
		);
		children.extend(
			diagnostic
				.help
				.iter()
				.map(|help| child("help", help, Vec::new())),
		);
		if let Some(fix) = &diagnostic.fix {
			let applicability = match fix.safety {
				Safety::Safe => "MachineApplicable",
				Safety::Unsafe => "MaybeIncorrect",
			};
			let spans = fix
				.edits
				.iter()
				.map(|edit| {
					self.json_span(
						&edit.file,
						edit.range.clone(),
						true,
						None,
						Some((&edit.replacement, applicability)),
					)
				})
				.collect();
			children.push(child("help", &fix.message, spans));
		}
		json!({
			"$message_type": "diagnostic",
			"message": diagnostic.message,
			"code": if diagnostic.rule.is_empty() {
				Value::Null
			} else {
				json!({ "code": diagnostic.rule, "explanation": null })
			},
			"level": match diagnostic.level {
				Level::Deny => "error",
				_ => "warning",
			},
			"spans": spans,
			"children": children,
			"rendered": rendered,
		})
	}

	/// A rustc JSON span. Paths are absolute, so a consumer needn't know the folder they're from.
	fn json_span(
		&mut self,
		file: &Path,
		range: Range<usize>,
		primary: bool,
		label: Option<&str>,
		suggestion: Option<(&str, &str)>,
	) -> Value {
		let text = self.sources.text(file).to_owned();
		let range = clamp(range, &text);
		let (line_start, column_start) = position(&text, range.start);
		let (line_end, column_end) = position(&text, range.end);
		let lines: Vec<Value> = text
			.split_inclusive('\n')
			.enumerate()
			.skip(line_start - 1)
			.take(line_end - line_start + 1)
			.map(|(index, line)| {
				let line = line.trim_end_matches('\n');
				let number = index + 1;
				let highlight_start = if number == line_start {
					column_start
				} else {
					1
				};
				let highlight_end = if number == line_end {
					column_end
				} else {
					line.chars().count() + 1
				};
				json!({
					"text": line,
					"highlight_start": highlight_start,
					"highlight_end": highlight_end,
				})
			})
			.collect();
		json!({
			"file_name": file.to_string_lossy(),
			"byte_start": range.start,
			"byte_end": range.end,
			"line_start": line_start,
			"line_end": line_end,
			"column_start": column_start,
			"column_end": column_end,
			"is_primary": primary,
			"text": lines,
			"label": label,
			"suggested_replacement": suggestion.map(|(replacement, _)| replacement),
			"suggestion_applicability": suggestion.map(|(_, applicability)| applicability),
			"expansion": null,
		})
	}

	/// `path` as text shows it: relative to the current folder when it's under it.
	fn display(&self, path: &Path) -> String {
		path
			.strip_prefix(&self.cwd)
			.unwrap_or(path)
			.to_string_lossy()
			.into_owned()
	}
}

/// `range`, kept within `text` and on character boundaries.
fn clamp(range: Range<usize>, text: &str) -> Range<usize> {
	let fit = |mut offset: usize| {
		offset = offset.min(text.len());
		while !text.is_char_boundary(offset) {
			offset -= 1;
		}
		offset
	};
	let start = fit(range.start);
	start..fit(range.end).max(start)
}

/// An edit's range and replacement as a patch shows them. An edit of whole lines, newline included,
/// is shown without the newline, so the line after it doesn't look replaced too; lines added at the
/// end of the file are shown after its last line, not run on to it.
fn shown(range: Range<usize>, replacement: &str, text: &str) -> (Range<usize>, String) {
	match replacement.strip_suffix('\n') {
		Some(trimmed) if !range.is_empty() && text[range.clone()].ends_with('\n') => {
			(range.start..range.end - 1, trimmed.to_owned())
		}
		Some(trimmed) if range.is_empty() && range.start == text.len() && text.ends_with('\n') => {
			let end = text.len() - 1;
			(end..end, format!("\n{trimmed}"))
		}
		_ => (range, replacement.to_owned()),
	}
}

/// The 1-based line and column (in characters) of byte `offset` in `text`.
fn position(text: &str, offset: usize) -> (usize, usize) {
	let before = &text[..offset];
	let line = before.matches('\n').count() + 1;
	let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
	(line, column)
}

fn plural(count: usize, word: &str) -> String {
	match (count, word) {
		(1, _) => format!("1 {word}"),
		(_, "fix") => format!("{count} fixes"),
		_ => format!("{count} {word}s"),
	}
}
