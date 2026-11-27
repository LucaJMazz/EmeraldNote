//! Calculator: a floating panel with scientific functions.
//!
//! The calculator is a small draggable panel that can be opened from a toolbar
//! button or keyboard shortcut. It handles trig, logs, powers, roots, π, e,
//! parentheses, with a degrees/radians switch. An "Insert" button puts the
//! result on the page as a text box like "2+3*4 = 14".

use std::f64::consts::PI;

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

        eframe::egui::Window::new("Calculator")
            .id(eframe::egui::Id::unique("calculator_window"))
            .collapsible(false)
            .resizable(false)
            .fixed_pos(window_pos)
            .default_width(320.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);

                // Handle Escape FIRST - close calculator
                if ui.input(|i| i.key_pressed(eframe::egui::Key::Escape)) {
                    self.expression.clear();
                    self.result = None;
                    self.error = None;
                    self.visible = false;
                    return;
                }

                let mut expr = self.expression.clone();
                let response = ui.add(
                    eframe::egui::TextEdit::singleline(&mut expr)
                        .id(eframe::egui::Id::unique("calc_input"))
                        .font(eframe::egui::FontId::monospace(18.0))
                        .desired_width(f32::INFINITY)
                        .margin(eframe::egui::vec2(8.0, 8.0)),
                );
                if response.changed() {
                    self.expression = expr;
                    self.evaluate();
                }
                if response.lost_focus() && ui.input(|i| i.key_pressed(eframe::egui::Key::Enter)) {
                    self.evaluate();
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
                                if ui.button(btn).clicked() {
                                    self.handle_button(btn);
                                }
                            }
                            ui.end_row();
                        }
                        // Last row
                        if ui.button("0").clicked() {
                            self.insert_text("0");
                        }
                        if ui.button(".").clicked() {
                            self.insert_text(".");
                        }
                        if ui.button("+").clicked() {
                            self.insert_text("+");
                        }
                        if ui.button("Insert").clicked() {
                            if let Some(val) = self.result {
                                insert_text = Some(format!(
                                    "{} = {}",
                                    self.expression,
                                    Self::format_number(val)
                                ));
                            }
                        }
                        ui.end_row();
                    });
            });
        insert_text
    }

    fn handle_button(&mut self, btn: &str) {
        match btn {
            "C" => {
                self.expression.clear();
                self.result = None;
                self.error = None;
            }
            "←" => {
                self.expression.pop();
                self.evaluate();
            }
            "=" => {
                self.evaluate();
            }
            _ => self.insert_text(btn),
        }
    }

    fn insert_text(&mut self, text: &str) {
        self.expression.push_str(text);
        self.evaluate();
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
