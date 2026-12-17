//! The stylesheet of a style add-on: what it may hold, and how the app
//! points it at the files of its package.
//!
//! The text is read with `cssparser`'s tokenizer (never matched with
//! patterns) into a tree of tokens and blocks, then checked against an
//! allow-list: a few at-rules, property names of a plain form, URLs naming
//! only files of the package, and colours only through the theme's tokens
//! (`var(--…)`) or neutral black and white.

use cssparser::{ParseError, ParseErrorKind, Parser, Token};

/// Deepest nesting of blocks and functions read.
const MAX_DEPTH: usize = 32;

/// The at-rules a style may use.
const AT_RULES: [&str; 5] = ["font-face", "keyframes", "media", "supports", "container"];

/// The colour functions: a literal colour unless a `var()` is inside.
const COLOUR_FUNCTIONS: [&str; 10] = [
    "rgb", "rgba", "hsl", "hsla", "hwb", "lab", "lch", "oklab", "oklch", "color",
];

/// Why the stylesheet of a style was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StyleCssError {
    #[error("the stylesheet cannot be read (line {line})")]
    Parse { line: u32 },
    #[error("the at-rule @{0} is not allowed in a style")]
    AtRule(String),
    #[error("\"{0}\" is not a file of the style (url() may only name a file of the package)")]
    Url(String),
    #[error(
        "line {line}: the colour {value} is not allowed (colours come from the theme: var(--…))"
    )]
    Colour { line: u32, value: String },
    #[error("the property {0} is not allowed in a style")]
    Property(String),
    #[error("the stylesheet nests blocks too deeply")]
    TooDeep,
}

/// What a block is.
#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Function(String),
    Paren,
    Square,
    Curly,
}

/// A token, reduced to what the checks need.
#[derive(Debug, Clone, PartialEq)]
enum Tk {
    Ident(String),
    AtKeyword(String),
    Hash(String),
    Url(String),
    BadUrl,
    Str(String),
    /// A number or a percentage, as a channel 0–255.
    Channel(f32),
    Colon,
    Semicolon,
    Space,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
enum Node {
    Tok {
        tk: Tk,
        line: u32,
        start: usize,
        end: usize,
    },
    Block {
        kind: Kind,
        children: Vec<Node>,
        line: u32,
        start: usize,
        end: usize,
    },
}

impl Node {
    fn is_space(&self) -> bool {
        matches!(self, Node::Tok { tk: Tk::Space, .. })
    }
}

fn reduce(token: &Token) -> Tk {
    match token {
        Token::Ident(s) => Tk::Ident(s.to_string()),
        Token::AtKeyword(s) => Tk::AtKeyword(s.to_string()),
        Token::Hash(s) | Token::IDHash(s) => Tk::Hash(s.to_string()),
        Token::UnquotedUrl(s) => Tk::Url(s.to_string()),
        Token::BadUrl(_) => Tk::BadUrl,
        Token::QuotedString(s) => Tk::Str(s.to_string()),
        Token::Number { value, .. } => Tk::Channel(*value),
        Token::Percentage { unit_value, .. } => Tk::Channel(unit_value * 255.0),
        Token::Colon => Tk::Colon,
        Token::Semicolon => Tk::Semicolon,
        Token::WhiteSpace(_) | Token::Comment(_) => Tk::Space,
        _ => Tk::Other,
    }
}

/// Reads `p` to its end into a tree.
fn build(p: &mut Parser<'_>, depth: usize) -> Result<Vec<Node>, StyleCssError> {
    let mut nodes = Vec::new();
    loop {
        let start = p.position().byte_index();
        let line = p.current_source_location().line + 1;
        let token = match p.next_including_whitespace_and_comments() {
            Ok(t) => t.clone(),
            Err(_) => break,
        };
        let kind = match &token {
            Token::Function(name) => Some(Kind::Function(name.to_ascii_lowercase())),
            Token::ParenthesisBlock => Some(Kind::Paren),
            Token::SquareBracketBlock => Some(Kind::Square),
            Token::CurlyBracketBlock => Some(Kind::Curly),
            _ => None,
        };
        // A closer the parser hands back is one with no opener: it would
        // close the `@layer style` the sheet is wrapped in.
        if matches!(
            token,
            Token::CloseCurlyBracket | Token::CloseParenthesis | Token::CloseSquareBracket
        ) {
            return Err(StyleCssError::Parse { line });
        }
        let Some(kind) = kind else {
            let end = p.position().byte_index();
            nodes.push(Node::Tok {
                tk: reduce(&token),
                line,
                start,
                end,
            });
            continue;
        };
        if depth >= MAX_DEPTH {
            return Err(StyleCssError::TooDeep);
        }
        let children = p
            .parse_nested_block(|q| build(q, depth + 1).map_err(ParseError::custom))
            .map_err(|e: ParseError<StyleCssError>| match e.kind {
                ParseErrorKind::Custom(inner) => inner,
                ParseErrorKind::Basic(_) => StyleCssError::Parse { line },
            })?;
        let end = p.position().byte_index();
        nodes.push(Node::Block {
            kind,
            children,
            line,
            start,
            end,
        });
    }
    Ok(nodes)
}

fn tree(css: &str) -> Result<Vec<Node>, StyleCssError> {
    let mut parser = Parser::new(css);
    build(&mut parser, 0)
}

/// Checks the stylesheet of a style whose package holds `files`.
pub fn check_style_css(css: &str, files: &[&str]) -> Result<(), StyleCssError> {
    let nodes = tree(css)?;
    let checker = Checker { css, files };
    checker.list(&nodes)
}

struct Checker<'a> {
    css: &'a str,
    files: &'a [&'a str],
}

impl Checker<'_> {
    /// A list of rules or declarations (the two are read alike).
    fn list(&self, nodes: &[Node]) -> Result<(), StyleCssError> {
        let mut item: Vec<&Node> = Vec::new();
        for node in nodes {
            match node {
                Node::Tok {
                    tk: Tk::Semicolon, ..
                } => {
                    self.item(&item, None)?;
                    item.clear();
                }
                Node::Block {
                    kind: Kind::Curly,
                    children,
                    ..
                } => {
                    self.item(&item, Some(children))?;
                    item.clear();
                }
                _ => item.push(node),
            }
        }
        self.item(&item, None)
    }

    fn item(&self, item: &[&Node], block: Option<&Vec<Node>>) -> Result<(), StyleCssError> {
        let item: Vec<&Node> = item.iter().copied().skip_while(|n| n.is_space()).collect();
        // An at-rule is only ever at the start of an item: one further on
        // (after a stray token) is refused like an unknown one.
        if let Some(Node::Tok {
            tk: Tk::AtKeyword(name),
            ..
        }) = item.iter().skip(1).find(|n| {
            matches!(
                n,
                Node::Tok {
                    tk: Tk::AtKeyword(_),
                    ..
                }
            )
        }) {
            return Err(StyleCssError::AtRule(name.to_ascii_lowercase()));
        }
        if let Some(Node::Tok {
            tk: Tk::AtKeyword(name),
            ..
        }) = item.first()
        {
            let name = name.to_ascii_lowercase();
            if !AT_RULES.contains(&name.as_str()) {
                return Err(StyleCssError::AtRule(name));
            }
            self.values(&item[1..], false)?;
            return match block {
                Some(children) => self.list(children),
                None => Ok(()),
            };
        }
        if let Some(children) = block {
            // A rule: its selector loads nothing; its block is checked.
            return self.list(children);
        }
        let colon = item
            .iter()
            .position(|n| matches!(n, Node::Tok { tk: Tk::Colon, .. }));
        match (item.first(), colon) {
            (
                Some(Node::Tok {
                    tk: Tk::Ident(name),
                    ..
                }),
                Some(at),
            ) => {
                check_property(name)?;
                self.values(&item[at + 1..], true)
            }
            _ => self.values(&item, true),
        }
    }

    fn values(&self, nodes: &[&Node], colours: bool) -> Result<(), StyleCssError> {
        for node in nodes {
            self.value(node, colours)?;
        }
        Ok(())
    }

    fn value(&self, node: &Node, colours: bool) -> Result<(), StyleCssError> {
        match node {
            Node::Tok {
                tk: Tk::Hash(h),
                line,
                ..
            } if colours => Err(StyleCssError::Colour {
                line: *line,
                value: format!("#{h}"),
            }),
            Node::Tok {
                tk: Tk::Ident(name),
                line,
                ..
            } if colours => {
                let lower = name.to_ascii_lowercase();
                let named = cssparser::color::parse_named_color(&lower).is_ok();
                if named && lower != "black" && lower != "white" {
                    return Err(StyleCssError::Colour {
                        line: *line,
                        value: name.clone(),
                    });
                }
                Ok(())
            }
            Node::Tok { tk: Tk::Url(u), .. } => self.file(u),
            Node::Tok { tk: Tk::BadUrl, .. } => Err(StyleCssError::Url("a malformed url()".into())),
            Node::Tok { .. } => Ok(()),
            Node::Block {
                kind: Kind::Function(name),
                children,
                line,
                start,
                end,
            } => {
                match name.as_str() {
                    "expression" => Err(StyleCssError::Property("expression()".into())),
                    "url" | "src" => {
                        let file = children.iter().find_map(|c| match c {
                            Node::Tok {
                                tk: Tk::Str(s) | Tk::Ident(s),
                                ..
                            } => Some(s.as_str()),
                            _ => None,
                        });
                        self.file(file.unwrap_or(""))
                    }
                    "image-set" | "-webkit-image-set" => {
                        // A bare string there is a URL too.
                        for child in children {
                            if let Node::Tok { tk: Tk::Str(s), .. } = child {
                                self.file(s)?;
                            }
                        }
                        self.values(&children.iter().collect::<Vec<_>>(), colours)
                    }
                    f if colours && COLOUR_FUNCTIONS.contains(&f) && !has_var(children) => {
                        if neutral(f, children) {
                            Ok(())
                        } else {
                            Err(StyleCssError::Colour {
                                line: *line,
                                value: self.css[*start..*end].to_owned(),
                            })
                        }
                    }
                    _ => self.values(&children.iter().collect::<Vec<_>>(), colours),
                }
            }
            Node::Block { children, .. } => {
                self.values(&children.iter().collect::<Vec<_>>(), colours)
            }
        }
    }

    fn file(&self, name: &str) -> Result<(), StyleCssError> {
        let plain = !name.is_empty() && !name.contains(['/', '\\', ':']) && !name.contains("..");
        if plain && self.files.contains(&name) {
            Ok(())
        } else {
            Err(StyleCssError::Url(name.to_owned()))
        }
    }
}

/// A property name a style may set: a custom property, or a lower-case
/// name, `-webkit-` prefixed at most; never a legacy script hook.
fn check_property(name: &str) -> Result<(), StyleCssError> {
    if name.starts_with("--") {
        return Ok(());
    }
    let plain = name.chars().all(|c| c.is_ascii_lowercase() || c == '-');
    let prefix_ok = !name.starts_with('-') || name.starts_with("-webkit-");
    if plain && prefix_ok && name != "behavior" && !name.ends_with("-binding") {
        Ok(())
    } else {
        Err(StyleCssError::Property(name.to_owned()))
    }
}

fn has_var(nodes: &[Node]) -> bool {
    nodes.iter().any(|n| match n {
        Node::Block {
            kind: Kind::Function(f),
            ..
        } if f == "var" => true,
        Node::Block { children, .. } => has_var(children),
        _ => false,
    })
}

/// `rgb()` / `rgba()` of pure black or pure white, any alpha.
fn neutral(function: &str, children: &[Node]) -> bool {
    if function != "rgb" && function != "rgba" {
        return false;
    }
    let channels: Vec<f32> = children
        .iter()
        .filter_map(|c| match c {
            Node::Tok {
                tk: Tk::Channel(v), ..
            } => Some(*v),
            _ => None,
        })
        .take(3)
        .collect();
    channels.len() == 3
        && (channels.iter().all(|v| *v == 0.0) || channels.iter().all(|v| *v == 255.0))
}

/// The stylesheet as the page gets it: every `url(<file>)` pointed at
/// `<base_url>/<file>`, the whole inside `@layer style`. Meant for a
/// stylesheet [`check_style_css`] accepted.
pub fn rewrite_style_css(css: &str, base_url: &str) -> String {
    let mut urls = Vec::new();
    if let Ok(nodes) = tree(css) {
        collect_urls(&nodes, &mut urls);
    }
    urls.sort_by_key(|(start, _, _)| *start);
    let mut out = String::with_capacity(css.len() + 64);
    out.push_str("@layer style {\n");
    let mut at = 0;
    for (start, end, file) in urls {
        if start < at {
            continue;
        }
        out.push_str(&css[at..start]);
        out.push_str(&format!("url(\"{base_url}/{}\")", file.replace('"', "%22")));
        at = end;
    }
    out.push_str(&css[at..]);
    out.push_str("\n}\n");
    out
}

fn collect_urls(nodes: &[Node], urls: &mut Vec<(usize, usize, String)>) {
    for node in nodes {
        match node {
            Node::Tok {
                tk: Tk::Url(u),
                start,
                end,
                ..
            } => urls.push((*start, *end, u.clone())),
            Node::Block {
                kind: Kind::Function(f),
                children,
                start,
                end,
                ..
            } if f == "url" || f == "src" => {
                if let Some(file) = children.iter().find_map(|c| match c {
                    Node::Tok {
                        tk: Tk::Str(s) | Tk::Ident(s),
                        ..
                    } => Some(s.clone()),
                    _ => None,
                }) {
                    urls.push((*start, *end, file));
                }
            }
            Node::Block {
                kind: Kind::Function(f),
                children,
                ..
            } if f == "image-set" || f == "-webkit-image-set" => {
                for child in children {
                    if let Node::Tok {
                        tk: Tk::Str(s),
                        start,
                        end,
                        ..
                    } = child
                    {
                        urls.push((*start, *end, s.clone()));
                    }
                }
                collect_urls(children, urls);
            }
            Node::Block { children, .. } => collect_urls(children, urls),
            Node::Tok { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: [&str; 3] = ["a.png", "patrick-hand.woff2", "OFL.txt"];

    fn check(css: &str) -> Result<(), StyleCssError> {
        check_style_css(css, &FILES)
    }

    #[test]
    fn accepts_tokens_and_layout() {
        let css = r#"
            [data-part="app-frame"] { display: grid; grid-template-areas: "top" "nav" "page"; }
            [data-part="nav"] { order: -1; flex-direction: row; border-radius: var(--radius-card); }
            [data-part="button"]:hover { background: color-mix(in srgb, var(--acc) 40%, transparent); }
            [data-part="card"] { box-shadow: 0 1px 2px rgb(from var(--tx) r g b / .3); color: currentColor; }
            @media (max-width: 800px) { [data-part="nav"] { display: none; } }
            @keyframes pop { from { opacity: 0 } 50% { opacity: .5 } to { opacity: 1 } }
            @supports (display: grid) { [data-part="page"] { --gap: 8px; } }
            @container (min-width: 400px) { [data-part="media-card"] { -webkit-line-clamp: 2; } }
        "#;
        assert_eq!(check(css), Ok(()));
    }

    #[test]
    fn accepts_neutral_black_white() {
        let css = "a { border-color: rgb(0 0 0 / .4) rgba(255,255,255,.6) white black; \
                   box-shadow: inset 1px 1px rgb(100% 100% 100%); }";
        assert_eq!(check(css), Ok(()));
    }

    #[test]
    fn refuses_a_stray_closing_brace() {
        // It would close `@layer style` early once the sheet is wrapped.
        let escape = "a{gap:1px} } @layer base { [data-part=nav] { display:none !important } }";
        assert!(check(escape).is_err());
        assert!(check("} [data-part=nav]{display:none}").is_err());
        assert!(check("a { gap: 1px; ) }").is_err());
        assert!(check("a ] { gap: 1px }").is_err());
    }

    #[test]
    fn refuses_an_at_rule_after_a_stray_token() {
        assert!(matches!(
            check("x @layer base { a { gap: 1px } }"),
            Err(StyleCssError::AtRule(_))
        ));
        assert!(matches!(
            check("x; @import \"a.css\";"),
            Err(StyleCssError::AtRule(_))
        ));
    }

    #[test]
    fn refuses_hex() {
        assert!(matches!(
            check("a { color: #ff0000; }"),
            Err(StyleCssError::Colour { line: 1, .. })
        ));
    }

    #[test]
    fn refuses_named() {
        assert!(matches!(
            check("a {\n  background: teal;\n}"),
            Err(StyleCssError::Colour { line: 2, .. })
        ));
    }

    #[test]
    fn refuses_literal_rgb() {
        assert!(matches!(
            check("a { color: rgb(12,34,56); }"),
            Err(StyleCssError::Colour { .. })
        ));
        assert!(matches!(
            check("a { color: hsl(120 50% 50%); }"),
            Err(StyleCssError::Colour { .. })
        ));
    }

    #[test]
    fn id_selector_is_fine() {
        assert_eq!(check("#app [data-part=\"nav\"] { gap: 4px; }"), Ok(()));
    }

    #[test]
    fn refuses_import() {
        assert_eq!(
            check("@import 'x.css';"),
            Err(StyleCssError::AtRule("import".into()))
        );
    }

    #[test]
    fn refuses_layer() {
        assert_eq!(
            check("@layer base { a { gap: 1px } }"),
            Err(StyleCssError::AtRule("layer".into()))
        );
    }

    #[test]
    fn refuses_remote_url() {
        for bad in [
            "url(https://x/y.png)",
            "url(//x/y.png)",
            "url(../a.png)",
            "url(a/b.png)",
            "url('data:image/png;base64,AAAA')",
            "image-set(\"http://x/a.png\" 1x)",
        ] {
            assert!(
                matches!(
                    check(&format!("a {{ background: {bad}; }}")),
                    Err(StyleCssError::Url(_))
                ),
                "{bad}"
            );
        }
    }

    #[test]
    fn refuses_unlisted_file() {
        assert_eq!(
            check("a { background: url(b.png); }"),
            Err(StyleCssError::Url("b.png".into()))
        );
    }

    #[test]
    fn accepts_listed_font() {
        let css = "@font-face { font-family: Hand; src: local(\"Patrick Hand\"), \
                   url(patrick-hand.woff2) format(\"woff2\"); } a { background: url('a.png'); }";
        assert_eq!(check(css), Ok(()));
    }

    #[test]
    fn refuses_behavior() {
        assert_eq!(
            check("a { behavior: url(a.png); }"),
            Err(StyleCssError::Property("behavior".into()))
        );
    }

    #[test]
    fn refuses_moz_binding() {
        assert!(matches!(
            check("a { -moz-binding: url(a.png); }"),
            Err(StyleCssError::Property(_))
        ));
    }

    #[test]
    fn refuses_expression() {
        assert!(matches!(
            check("a { width: expression(alert(1)); }"),
            Err(StyleCssError::Property(_))
        ));
    }

    #[test]
    fn refuses_moz_prefix() {
        assert!(matches!(
            check("a { -moz-appearance: none; }"),
            Err(StyleCssError::Property(_))
        ));
    }

    #[test]
    fn rewrite_points_to_base_and_wraps_layer() {
        let base = "http://thumb.localhost/style/x@1.0.0";
        let out = rewrite_style_css(
            "a { background: url(a.png) } b { src: url('OFL.txt') }",
            base,
        );
        assert!(out.starts_with("@layer style {"), "{out}");
        assert!(
            out.contains("url(\"http://thumb.localhost/style/x@1.0.0/a.png\")"),
            "{out}"
        );
        assert!(
            out.contains("url(\"http://thumb.localhost/style/x@1.0.0/OFL.txt\")"),
            "{out}"
        );
        assert!(out.trim_end().ends_with('}'));
    }

    #[test]
    fn refuses_too_deep() {
        let css = format!("a {{ width: {}1{}; }}", "calc(".repeat(40), ")".repeat(40));
        assert_eq!(check(&css), Err(StyleCssError::TooDeep));
    }
}
