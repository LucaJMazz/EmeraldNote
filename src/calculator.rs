//! Calculator: a floating panel with scientific functions.
//!
//! The calculator is a small draggable panel that can be opened from a toolbar
//! button or keyboard shortcut. It handles trig, logs, powers, roots, π, e,
//! parentheses, with a degrees/radians switch. An "Insert" button puts the
//! result on the page as a text box like "2+3*4 = 14".

use std::f64::consts::PI;

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{text_edit::TextEditState, Button, Key};

/// Calculator state.
#[derive(Clone, Default)]
pub struct Calculator {
    pub expression: String,
    pub result: Option<f64>,
    pub error: Option<String>,
    pub degrees: bool,
    pub visible: bool,
    pub pos: eframe::egui::Pos2,
    _dragging: bool,
    _drag_offset: eframe::egui::Vec2,
    /// Request keyboard focus on next frame.
    pub request_focus: bool,
    /// Clear expression on next open (set when C key pressed).
    pub clear_on_open: bool,
}

impl Calculator {
    pub fn toggle(&mut self) {
        self.visible = !self.visible;
        if self.visible {
            self.pos = eframe::egui::pos2(100.0, 100.0);
        }
    }

    pub fn open_at(&mut self, pos: eframe::egui::Pos2) {
        self.visible = true;
        self.pos = pos;
        self.request_focus = true;
    }

    pub fn show(
        &mut self,
        ctx: &eframe::egui::Context,
        viewport: eframe::egui::Rect,
    ) -> Option<String> {
        let mut insert_text = None;
        if !self.visible {
            return None;
        }

        // Handle clear on open
        if self.clear_on_open {
            self.expression.clear();
            self.result = None;
            self.error = None;
            self.clear_on_open = false;
        }

        // Handle focus request
        if self.request_focus {
            ctx.memory_mut(|mem| mem.request_focus(eframe::egui::Id::unique("calc_input")));
            self.request_focus = false;
        }

        // Keep window on screen
        let mut window_pos = self.pos;
        if window_pos.x + 320.0 > viewport.max.x {
            window_pos.x = viewport.max.x - 320.0;
        }
        if window_pos.y + 300.0 > viewport.max.y {
            window_pos.y = viewport.max.y - 300.0;
        }
        window_pos.x = window_pos.x.max(viewport.min.x);
        window_pos.y = window_pos.y.max(viewport.min.y);

        let input_id = eframe::egui::Id::unique("calc_input");

        let window_response = eframe::egui::Window::new("Calculator")
            .id(eframe::egui::Id::unique("calculator_window"))
            .collapsible(false)
            .resizable(false)
            // `current_pos` lets us open at the pointer but also follows the
            // user dragging the title bar (captured below).
            .current_pos(window_pos)
            .constrain_to(viewport)
            .default_width(320.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);

                // Handle Escape FIRST - close calculator
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.expression.clear();
                    self.result = None;
                    self.error = None;
                    self.visible = false;
                    return;
                }

                let mut expr = self.expression.clone();
                let response = ui.add(
                    eframe::egui::TextEdit::singleline(&mut expr)
                        .id(input_id)
                        .font(eframe::egui::FontId::monospace(18.0))
                        .desired_width(f32::INFINITY)
                        .margin(eframe::egui::vec2(8.0, 8.0)),
                );
                if response.changed() {
                    self.expression = expr;
                    self.evaluate();
                }
                // Enter works while the field still has focus, and when the
                // field reports that Enter made it lose focus.
                let enter_pressed = ui.input(|i| i.key_pressed(Key::Enter));
                if enter_pressed && (response.has_focus() || response.lost_focus()) {
                    self.evaluate();
                    self.request_focus = true;
                }
                ui.add_space(4.0);

                if let Some(err) = &self.error {
                    ui.label(
                        eframe::egui::RichText::new(err)
                            .color(eframe::egui::Color32::RED)
                            .size(14.0),
                    );
                } else if let Some(val) = self.result {
                    ui.label(
                        eframe::egui::RichText::new(format!("= {}", Self::format_number(val)))
                            .size(18.0)
                            .color(eframe::egui::Color32::from_gray(200)),
                    );
                }
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.label("Angle mode:");
                    if ui.selectable_label(self.degrees, "Deg").clicked() {
                        self.degrees = true;
                        self.evaluate();
                    }
                    if ui.selectable_label(!self.degrees, "Rad").clicked() {
                        self.degrees = false;
                        self.evaluate();
                    }
                });
                ui.add_space(8.0);

                // Every button is the same size with the same gap, and the
                // last row keeps the five-column grid.
                const BUTTON: [f32; 2] = [56.0, 32.0];
                eframe::egui::Grid::new("calc_grid")
                    .num_columns(5)
                    .spacing([4.0, 4.0])
                    .show(ui, |ui| {
                        for row in [
                            ["sin", "cos", "tan", "asin", "acos"],
                            ["atan", "log", "ln", "sqrt", "cbrt"],
                            ["^", "π", "e", "(", ")"],
                            ["7", "8", "9", "/", "C"],
                            ["4", "5", "6", "*", "←"],
                            ["1", "2", "3", "-", "="],
                        ] {
                            for btn in row {
                                if ui.add_sized(BUTTON, Button::new(btn)).clicked() {
                                    self.handle_button(ui.ctx(), btn);
                                }
                            }
                            ui.end_row();
                        }
                        // Last row, padded to five cells.
                        if ui.add_sized(BUTTON, Button::new("0")).clicked() {
                            self.insert_text_at_cursor(ui.ctx(), "0");
                        }
                        if ui.add_sized(BUTTON, Button::new(".")).clicked() {
                            self.insert_text_at_cursor(ui.ctx(), ".");
                        }
                        if ui.add_sized(BUTTON, Button::new("+")).clicked() {
                            self.insert_text_at_cursor(ui.ctx(), "+");
                        }
                        if ui.add_sized(BUTTON, Button::new("Insert")).clicked() {
                            if let Some(val) = self.result {
                                insert_text = Some(format!(
                                    "{} = {}",
                                    self.expression,
                                    Self::format_number(val)
                                ));
                            }
                        }
                        ui.allocate_response(
                            eframe::egui::vec2(BUTTON[0], BUTTON[1]),
                            eframe::egui::Sense::hover(),
                        );
                        ui.end_row();
                    });
            });

        // Remember where the user dragged the window.
        if let Some(response) = window_response {
            self.pos = response.response.rect.min;
        }

        insert_text
    }

    fn handle_button(&mut self, ctx: &eframe::egui::Context, btn: &str) {
        match btn {
            "C" => {
                self.expression.clear();
                self.result = None;
                self.error = None;
                self.set_cursor(ctx, 0);
                self.request_focus = true;
            }
            "←" => {
                self.delete_at_cursor(ctx);
            }
            "=" => {
                self.evaluate();
                self.request_focus = true;
            }
            // Function buttons need the opening parenthesis so the expression
            // is immediately valid to type into.
            "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "log" | "ln" | "sqrt"
            | "cbrt" => {
                self.insert_text_at_cursor(ctx, &format!("{}(", btn));
            }
            _ => {
                self.insert_text_at_cursor(ctx, btn);
            }
        }
    }

    /// Insert text at the text cursor, replacing a selection if there is one.
    /// The cursor ends up just after the inserted text and keeps focus.
    fn insert_text_at_cursor(&mut self, ctx: &eframe::egui::Context, text: &str) {
        let id = eframe::egui::Id::unique("calc_input");
        let state = TextEditState::load(ctx, id);
        let range = state
            .as_ref()
            .and_then(|s| s.cursor.char_range());
        let char_len = self.expression.chars().count();
        let (start, end) = match range {
            Some(r) => {
                let a = r.primary.index.0.min(char_len);
                let b = r.secondary.index.0.min(char_len);
                (a.min(b), a.max(b))
            }
            None => (char_len, char_len),
        };

        let (new_expr, cursor) = replace_char_range(&self.expression, start, end, text);
        self.expression = new_expr;
        self.set_cursor(ctx, cursor);
        self.request_focus = true;
        self.evaluate();
    }

    fn delete_at_cursor(&mut self, ctx: &eframe::egui::Context) {
        let id = eframe::egui::Id::unique("calc_input");
        let state = TextEditState::load(ctx, id);
        let range = state.as_ref().and_then(|s| s.cursor.char_range());
        let char_len = self.expression.chars().count();
        let (start, end) = match range {
            Some(r) => {
                let a = r.primary.index.0.min(char_len);
                let b = r.secondary.index.0.min(char_len);
                (a.min(b), a.max(b))
            }
            None => (char_len, char_len),
        };
        let (start, end) = if start == end {
            (start.saturating_sub(1), end)
        } else {
            (start, end)
        };
        if start == end {
            return;
        }
        let (new_expr, cursor) = replace_char_range(&self.expression, start, end, "");
        self.expression = new_expr;
        self.set_cursor(ctx, cursor);
        self.request_focus = true;
        self.evaluate();
    }

    fn set_cursor(&self, ctx: &eframe::egui::Context, index: usize) {
        let id = eframe::egui::Id::unique("calc_input");
        let mut state = TextEditState::load(ctx, id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(index))));
        state.store(ctx, id);
    }

    fn evaluate(&mut self) {
        self.error = None;
        self.result = None;
        if self.expression.trim().is_empty() {
            return;
        }
        match Self::parse_and_eval(&self.expression, self.degrees) {
            Ok(val) => self.result = Some(val),
            Err(e) => self.error = Some(e),
        }
    }

    fn format_number(n: f64) -> String {
        if n.is_nan() {
            "NaN".to_string()
        } else if n.is_infinite() {
            if n > 0.0 { "∞" } else { "-∞" }.to_string()
        } else if n.abs() >= 1e12 || (n.abs() > 0.0 && n.abs() < 1e-6) {
            format!("{:.6e}", n)
        } else if (n - n.round()).abs() < 1e-10 {
            format!("{}", n.round() as i64)
        } else {
            format!("{:.10}", n)
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string()
        }
    }

    fn parse_and_eval(expr: &str, degrees: bool) -> Result<f64, String> {
        let tokens = Self::tokenize(expr)?;
        let mut parser = Parser {
            tokens,
            pos: 0,
            degrees,
        };
        let result = parser.parse_expression()?;
        if parser.pos < parser.tokens.len() {
            return Err("Unexpected token".to_string());
        }
        Ok(result)
    }

    fn tokenize(expr: &str) -> Result<Vec<Token>, String> {
        let mut tokens = Vec::new();
        let mut chars = expr.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() {
                chars.next();
                continue;
            }
            if c.is_ascii_digit() || c == '.' {
                let mut num = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_ascii_digit() || c == '.' {
                        num.push(chars.next().unwrap());
                    } else {
                        break;
                    }
                }
                num.parse::<f64>()
                    .map(|n| tokens.push(Token::Number(n)))
                    .map_err(|_| format!("Invalid number: {}", num))?;
            } else if c == 'π' {
                // The pi button inserts the Unicode symbol; treat it exactly
                // like typing "pi".
                chars.next();
                tokens.push(Token::Ident("pi".to_string()));
            } else if c.is_ascii_alphabetic() {
                let mut ident = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_ascii_alphabetic() {
                        ident.push(chars.next().unwrap());
                    } else {
                        break;
                    }
                }
                tokens.push(Token::Ident(ident));
            } else {
                let op = match c {
                    '+' => Token::Plus,
                    '-' => Token::Minus,
                    '*' => Token::Star,
                    '/' => Token::Slash,
                    '^' => Token::Caret,
                    '(' => Token::LParen,
                    ')' => Token::RParen,
                    ',' => Token::Comma,
                    _ => return Err(format!("Unknown character: {}", c)),
                };
                tokens.push(op);
                chars.next();
            }
        }
        Ok(tokens)
    }
}

/// Convert a character index into a byte index, clamped to the end.
fn char_to_byte(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}

/// Replace the characters `start..end` with `text`, returning the new string
/// and the cursor position just after the inserted text.
fn replace_char_range(
    expression: &str,
    start: usize,
    end: usize,
    text: &str,
) -> (String, usize) {
    let start = start.min(end);
    let end = start.max(end);
    let start_byte = char_to_byte(expression, start);
    let end_byte = char_to_byte(expression, end);

    let mut result =
        String::with_capacity(expression.len() - (end_byte - start_byte) + text.len());
    result.push_str(&expression[..start_byte]);
    result.push_str(text);
    result.push_str(&expression[end_byte..]);

    (result, start + text.chars().count())
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    LParen,
    RParen,
    Comma,
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    degrees: bool,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }
    fn next(&mut self) -> Option<Token> {
        if self.pos < self.tokens.len() {
            let t = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(t)
        } else {
            None
        }
    }

    fn parse_expression(&mut self) -> Result<f64, String> {
        let mut left = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.next();
                    left += self.parse_term()?;
                }
                Token::Minus => {
                    self.next();
                    left -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Ok(left)
    }
    fn parse_term(&mut self) -> Result<f64, String> {
        let mut left = self.parse_power()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Star => {
                    self.next();
                    left *= self.parse_power()?;
                }
                Token::Slash => {
                    self.next();
                    let r = self.parse_power()?;
                    if r == 0.0 {
                        return Err("Division by zero".to_string());
                    }
                    left /= r;
                }
                _ => break,
            }
        }
        Ok(left)
    }
    fn parse_power(&mut self) -> Result<f64, String> {
        let mut left = self.parse_factor()?;
        while let Some(tok) = self.peek() {
            if matches!(tok, Token::Caret) {
                self.next();
                let r = self.parse_factor()?;
                left = left.powf(r);
            } else {
                break;
            }
        }
        Ok(left)
    }
    fn parse_factor(&mut self) -> Result<f64, String> {
        match self.next() {
            Some(Token::Number(n)) => Ok(n),
            Some(Token::Ident(name)) => self.parse_function(name),
            Some(Token::LParen) => {
                let v = self.parse_expression()?;
                match self.next() {
                    Some(Token::RParen) => Ok(v),
                    _ => Err("Missing closing parenthesis".to_string()),
                }
            }
            Some(Token::Minus) => Ok(-self.parse_factor()?),
            Some(Token::Plus) => self.parse_factor(),
            Some(other) => Err(format!("Unexpected token: {:?}", other)),
            None => Err("Unexpected end of input".to_string()),
        }
    }

    fn parse_function(&mut self, name: String) -> Result<f64, String> {
        let lname = name.to_lowercase();

        if lname == "pi" {
            return Ok(PI);
        }
        if lname == "e" {
            return Ok(std::f64::consts::E);
        }

        let funcs = [
            "sin", "cos", "tan", "asin", "acos", "atan", "log", "ln", "sqrt", "cbrt",
        ];
        if funcs.contains(&lname.as_str()) {
            match self.next() {
                Some(Token::LParen) => {
                    let arg = self.parse_expression()?;
                    match self.next() {
                        Some(Token::RParen) => {
                            let deg = self.degrees;
                            let result = if lname == "sin" {
                                (if deg { arg.to_radians() } else { arg }).sin()
                            } else if lname == "cos" {
                                (if deg { arg.to_radians() } else { arg }).cos()
                            } else if lname == "tan" {
                                (if deg { arg.to_radians() } else { arg }).tan()
                            } else if lname == "asin" {
                                if arg < -1.0 || arg > 1.0 {
                                    return Err("asin domain error".to_string());
                                }
                                let r = arg.asin();
                                if deg { r.to_degrees() } else { r }
                            } else if lname == "acos" {
                                if arg < -1.0 || arg > 1.0 {
                                    return Err("acos domain error".to_string());
                                }
                                let r = arg.acos();
                                if deg { r.to_degrees() } else { r }
                            } else if lname == "atan" {
                                let r = arg.atan();
                                if deg { r.to_degrees() } else { r }
                            } else if lname == "log" {
                                if arg <= 0.0 {
                                    return Err("log domain error".to_string());
                                }
                                arg.log10()
                            } else if lname == "ln" {
                                if arg <= 0.0 {
                                    return Err("ln domain error".to_string());
                                }
                                arg.ln()
                            } else if lname == "sqrt" {
                                if arg < 0.0 {
                                    return Err("sqrt domain error".to_string());
                                }
                                arg.sqrt()
                            } else if lname == "cbrt" {
                                arg.cbrt()
                            } else {
                                unreachable!()
                            };
                            Ok(result)
                        }
                        _ => Err("Expected ( after function".to_string()),
                    }
                }
                _ => Err("Expected ( after function".to_string()),
            }
        } else {
            Err(format!("Unknown function: {}", name))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(expr: &str) -> f64 {
        Calculator::parse_and_eval(expr, false).expect("expression should evaluate")
    }

    #[test]
    fn basic_arithmetic_and_precedence() {
        assert!((eval("2+3*4") - 14.0).abs() < 1e-9);
        assert!((eval("(2+3)*4") - 20.0).abs() < 1e-9);
        assert!((eval("2^3^2") - 64.0).abs() < 1e-9);
        assert!((eval("-5+2") + 3.0).abs() < 1e-9);
    }

    #[test]
    fn pi_works_as_name_and_symbol() {
        assert!((eval("pi") - PI).abs() < 1e-9);
        assert!((eval("π") - PI).abs() < 1e-9);
        assert!((eval("2*π") - 2.0 * PI).abs() < 1e-9);
        assert!((eval("sin(pi/2)") - 1.0).abs() < 1e-9);
    }

    #[test]
    fn degrees_mode_and_functions() {
        let v = Calculator::parse_and_eval("sin(90)", true).unwrap();
        assert!((v - 1.0).abs() < 1e-9);
        let v = Calculator::parse_and_eval("sqrt(9)", false).unwrap();
        assert!((v - 3.0).abs() < 1e-9);
        let v = Calculator::parse_and_eval("cbrt(27)", false).unwrap();
        assert!((v - 3.0).abs() < 1e-9);
        let v = Calculator::parse_and_eval("log(100)", false).unwrap();
        assert!((v - 2.0).abs() < 1e-9);
        let v = Calculator::parse_and_eval("ln(e)", false).unwrap();
        assert!((v - 1.0).abs() < 1e-9);
    }

    #[test]
    fn every_function_button_works() {
        let cases = [
            ("sin(0)", 0.0),
            ("cos(0)", 1.0),
            ("tan(0)", 0.0),
            ("asin(0)", 0.0),
            ("acos(1)", 0.0),
            ("atan(0)", 0.0),
            ("log(1)", 0.0),
            ("ln(1)", 0.0),
            ("sqrt(4)", 2.0),
            ("cbrt(8)", 2.0),
        ];
        for (expression, expected) in cases {
            let value = Calculator::parse_and_eval(expression, false)
                .unwrap_or_else(|e| panic!("{expression} failed: {e}"));
            assert!(
                (value - expected).abs() < 1e-9,
                "{expression} gave {value}, expected {expected}"
            );
        }
        assert!((eval("e") - std::f64::consts::E).abs() < 1e-9);
        assert!((eval("2^10") - 1024.0).abs() < 1e-9);
        assert!(Calculator::parse_and_eval("10%3", false).is_err());
    }

    #[test]
    fn invalid_input_returns_clear_errors() {
        assert!(Calculator::parse_and_eval("2+", false).is_err());
        assert!(Calculator::parse_and_eval("2/0", false).is_err());
        assert!(Calculator::parse_and_eval("2 $ 3", false).is_err());
        assert!(Calculator::parse_and_eval("sqrt(-1)", false).is_err());
        assert!(Calculator::parse_and_eval("(1+2", false).is_err());
        assert!(Calculator::parse_and_eval("", false).is_err());
    }

    #[test]
    fn insert_at_caret_moves_cursor_and_replaces_selection() {
        // Insert in the middle: "12" with the cursor after "1".
        let (text, cursor) = replace_char_range("12", 1, 1, "+");
        assert_eq!(text, "1+2");
        assert_eq!(cursor, 2, "cursor sits just after the inserted text");

        // Replace a selection.
        let (text, cursor) = replace_char_range("1234", 1, 3, "9");
        assert_eq!(text, "194");
        assert_eq!(cursor, 2);

        // Appending when there is no cursor state.
        let (text, cursor) = replace_char_range("2+3", 3, 3, "*4");
        assert_eq!(text, "2+3*4");
        assert_eq!(cursor, 5, "cursor tracks the full inserted text");

        // Multi-byte text must not split a character.
        let (text, cursor) = replace_char_range("π+1", 1, 1, "*2");
        assert_eq!(text, "π*2+1");
        assert_eq!(cursor, 3);
    }

    #[test]
    fn inserted_function_text_is_valid() {
        let (text, _) = replace_char_range("", 0, 0, "sin(");
        let (text, _) = replace_char_range(&text, text.chars().count(), text.chars().count(), "90)");
        assert!((Calculator::parse_and_eval(&text, true).unwrap() - 1.0).abs() < 1e-9);
    }
}
