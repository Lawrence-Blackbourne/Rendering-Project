#[cfg(not(test))]
pub use proc_macro::{
    Delimiter,
    Group,
    Ident,
    Literal,
    TokenStream,
    TokenTree,
    token_stream::IntoIter,
};

#[cfg(test)]
mod implementation {
    use std::fmt::{Display, Formatter};
    use std::iter::Peekable;
    use std::str::{Chars, FromStr};

    #[derive(Debug, Clone, Default)]
    pub struct TokenStream {
        items: Vec<TokenTree>,
    }

    impl TokenStream {
        pub fn new() -> Self {
            Self { items: Vec::new() }
        }

        pub fn is_empty(&self) -> bool {
            self.items.is_empty()
        }
    }

    impl IntoIterator for TokenStream {
        type Item = TokenTree;
        type IntoIter = IntoIter;

        fn into_iter(self) -> Self::IntoIter {
            self.items.into_iter()
        }
    }

    impl Display for TokenStream {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            let mut prev: Option<&TokenTree> = None;
            for item in &self.items {
                if let Some(prev) = prev {
                    match prev {
                        TokenTree::Punct(punct)
                            if punct.spacing() == Spacing::Joint => {}
                        _ => {
                            write!(f, " ")?;
                        }
                    }
                }
                prev = Some(item);
                write!(f, "{}", item)?;
            }
            Ok(())
        }
    }

    impl From<TokenTree> for TokenStream {
        fn from(value: TokenTree) -> Self {
            Self { items: vec![value] }
        }
    }

    impl FromIterator<TokenTree> for TokenStream {
        fn from_iter<T: IntoIterator<Item = TokenTree>>(iter: T) -> Self {
            Self {
                items: iter.into_iter().collect(),
            }
        }
    }

    /// This implementation does not consider many edge cases related to parsing the text.
    /// This is because it is designed for the use case of `token_handler.rs`.
    /// Any edge cases not explicitly mentioned should be assumed to not be considered.
    ///
    /// This code is also just for testing other code.
    /// During macro expansion, we use proc_macro::TokenStream.
    ///
    /// We assume all identifiers consist only of a-z and A-Z, as well as _ and 0-9.
    /// Identifiers cannot start with 0-9.
    ///
    /// Any unknown characters will be presented as punctuation.
    ///
    /// Delimiter::None should never be produced
    ///
    /// Doc comments are not supported.
    ///
    /// Literals supported:
    /// String (Without support for escaping strings).
    /// Positive base 10 integers with no suffix.
    impl FromStr for TokenStream {
        type Err = LexError;

        fn from_str(s: &str) -> Result<Self, Self::Err> {
            Self::from_chars_till_delimiter(&mut s.chars().peekable(), Delimiter::None)
        }
    }

    impl TokenStream {
        fn from_chars_till_delimiter(
            chars: &mut Peekable<Chars>,
            delimiter: Delimiter,
        ) -> Result<Self, LexError> {
            let mut token_trees = Vec::new();
            loop {
                match chars.next() {
                    Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                        let mut result = String::from(c);
                        while let Some(c) = chars.next_if(
                            |&c| c == '_' || c.is_ascii_alphanumeric()
                        ) {
                            result.push(c);
                        }
                        token_trees.push(TokenTree::Ident(Ident::new(&result, Span::call_site())))
                    }
                    Some(c) if let Some(new_delimiter) = opening_delimiter(c) => {
                        token_trees.push(TokenTree::Group(Group::new(
                            new_delimiter,
                            Self::from_chars_till_delimiter(chars, new_delimiter)?,
                        )))
                    }
                    Some(c) if let Some(new_delimiter) = closing_delimiter(c) => {
                        if new_delimiter == delimiter {
                            return Ok(Self {
                                items: token_trees
                            });
                        }
                        return Err(LexError::new(&format!(
                            "Found closing delimiter {:?} but {:?} expected",
                            new_delimiter, delimiter,
                        )));
                    }
                    Some(c) if c.is_whitespace() => {}
                    Some('"') => {
                        let mut buffer = String::new();
                        loop {
                            match chars.next() {
                                Some('"') => break,
                                Some(next) => {
                                    buffer.push(next);
                                }
                                None => {
                                    return Err(LexError::new("Expected closing quotation mark"));
                                }
                            }
                        }
                        token_trees.push(TokenTree::Literal(Literal::string(buffer.as_str())))
                    }
                    Some(c) if c.is_ascii_digit() => {
                        let mut buffer = String::from(c);
                        while let Some(c) = chars.next_if(|&c| c.is_ascii_digit()) {
                            buffer.push(c);
                        }
                        token_trees.push(TokenTree::Literal(Literal { item: buffer }))
                    }
                    Some(c) => {
                        if let Some(next) = chars.peek() && (
                            next.is_ascii_alphanumeric()
                            || opening_delimiter(*next).is_some()
                            || closing_delimiter(*next).is_some()
                            || next.is_whitespace()
                            || *next == '"'
                            || *next == '_'
                        ) {
                            token_trees.push(TokenTree::Punct(Punct::new(c, Spacing::Alone)))
                        } else if chars.peek().is_none() {
                            token_trees.push(TokenTree::Punct(Punct::new(c, Spacing::Alone)))
                        } else {
                            token_trees.push(TokenTree::Punct(Punct::new(c, Spacing::Joint)))
                        }
                    }
                    None => {
                        if delimiter == Delimiter::None {
                            return Ok(Self {
                                items: token_trees
                            });
                        }
                        return Err(LexError::new(&format!(
                            "Expected closing delimiter {:?} but reached end of stream",
                            delimiter,
                        )));
                    }
                }
            }
        }
    }

    #[derive(Debug, Clone)]
    pub enum TokenTree {
        Group(Group),
        Ident(Ident),
        Punct(Punct),
        Literal(Literal),
    }

    impl Display for TokenTree {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::Group(group) => group.fmt(f),
                Self::Ident(ident) => ident.fmt(f),
                Self::Punct(punct) => punct.fmt(f),
                Self::Literal(literal) => literal.fmt(f),
            }
        }
    }

    #[derive(Debug, Clone)]
    pub struct Group {
        delimiter: Delimiter,
        stream: TokenStream,
    }

    impl Group {
        pub fn new(delimiter: Delimiter, stream: TokenStream) -> Self {
            Self { delimiter, stream }
        }

        pub fn delimiter(&self) -> Delimiter {
            self.delimiter
        }

        pub fn stream(&self) -> TokenStream {
            self.stream.clone()
        }
    }

    impl Display for Group {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            match self.delimiter {
                Delimiter::Parenthesis => write!(f, "({})", self.stream),
                Delimiter::Brace => write!(f, "{{{}}}", self.stream),
                Delimiter::Bracket => write!(f, "[{}]", self.stream),
                Delimiter::None => write!(f, "{}", self.stream),
            }
        }
    }

    #[derive(Debug, Clone)]
    pub struct Ident {
        item: String,
    }

    impl Ident {
        pub fn new(string: &str, _: Span) -> Self {
            Self {
                item: String::from(string),
            }
        }
    }

    impl Display for Ident {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}", self.item)
        }
    }

    #[derive(Debug, Clone)]
    pub struct Punct {
        item: char,
        spacing: Spacing,
    }

    impl Punct {
        pub fn new(ch: char, spacing: Spacing) -> Self {
            Self { item: ch, spacing }
        }

        pub fn as_char(&self) -> char {
            self.item
        }

        pub fn spacing(&self) -> Spacing {
            self.spacing
        }
    }

    impl Display for Punct {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}", self.item)
        }
    }

    impl PartialEq<char> for Punct {
        fn eq(&self, other: &char) -> bool {
            self.item == *other
        }
    }

    #[derive(Debug, Clone)]
    pub struct Literal {
        item: String,
    }

    impl Literal {
        pub fn u32_unsuffixed(n: u32) -> Self {
            Self {
                item: n.to_string(),
            }
        }

        pub fn string(string: &str) -> Self {
            Self {
                item: format!("{string:?}"),
            }
        }
    }

    impl Display for Literal {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}", self.item)
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Delimiter {
        Parenthesis,
        Brace,
        Bracket,
        None,
    }

    pub struct Span {
        _private: (),
    }

    impl Span {
        pub fn call_site() -> Span {
            Span {
                _private: (),
            }
        }
    }

    #[derive(Debug)]
    pub struct LexError {
        error: String,
    }

    impl LexError {
        fn new(error: &str) -> Self {
            Self {
                error: String::from(error),
            }
        }
    }

    impl Display for LexError {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}", self.error)
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Spacing {
        Joint,
        Alone,
    }

    pub type IntoIter = <Vec<TokenTree> as IntoIterator>::IntoIter;

    fn opening_delimiter(c: char) -> Option<Delimiter> {
        match c {
            '(' => Some(Delimiter::Parenthesis),
            '{' => Some(Delimiter::Brace),
            '[' => Some(Delimiter::Bracket),
            _ => None,
        }
    }

    fn closing_delimiter(c: char) -> Option<Delimiter> {
        match c {
            ')' => Some(Delimiter::Parenthesis),
            '}' => Some(Delimiter::Brace),
            ']' => Some(Delimiter::Bracket),
            _ => None,
        }
    }
}

#[cfg(test)]
pub use implementation::*;

#[cfg(test)]
pub mod tests {
    use super::implementation::*;
    use std::fmt::{self, Write};
    use std::str::FromStr;

    #[test]
    fn test_token_stream() {
        let stream = TokenStream::new();
        assert!(stream.is_empty());

        let mut vec: Vec<_> = stream.into_iter().collect();
        vec.push(TokenTree::Punct(Punct::new('.', Spacing::Alone)));
        let stream = TokenStream::from_iter(vec);
        assert!(!stream.is_empty());
        let new_stream = TokenStream::from(TokenTree::Punct(Punct::new('.', Spacing::Alone)));
        assert_eq!(new_stream.to_string(), stream.to_string());
    }

    #[test]
    fn test_group() {
        let group = Group::new(
            Delimiter::Brace,
            TokenStream::from(TokenTree::Ident(Ident::new("test", Span::call_site()))),
        );
        assert_eq!(group.delimiter(), Delimiter::Brace);
        assert_eq!(group.stream().to_string(), "test");
    }

    #[test]
    fn test_punct() {
        let punct = Punct::new('.', Spacing::Alone);
        assert_eq!(punct.as_char(), '.');
        assert_eq!(punct.spacing(), Spacing::Alone);
        assert_eq!(punct, '.');
        assert_ne!(punct, '!');
    }

    #[test]
    fn test_from_str() {
        assert_token_stream_equality(TokenStream::from_str("").unwrap(), TokenStream::new());

        assert_token_stream_equality(
            TokenStream::from_str("Ident1 Ident2").unwrap(),
            TokenStream::from_iter(vec![
                TokenTree::Ident(Ident::new("Ident1", Span::call_site())),
                TokenTree::Ident(Ident::new("Ident2", Span::call_site())),
            ]),
        );

        assert_token_stream_equality(
            TokenStream::from_str(". =?> !").unwrap(),
            TokenStream::from_iter(vec![
                TokenTree::Punct(Punct::new('.', Spacing::Alone)),
                TokenTree::Punct(Punct::new('=', Spacing::Joint)),
                TokenTree::Punct(Punct::new('?', Spacing::Joint)),
                TokenTree::Punct(Punct::new('>', Spacing::Alone)),
                TokenTree::Punct(Punct::new('!', Spacing::Alone)),
            ]),
        );

        assert_token_stream_equality(
            TokenStream::from_str("!_test").unwrap(),
            TokenStream::from_iter(vec![
                TokenTree::Punct(Punct::new('!', Spacing::Alone)),
                TokenTree::Ident(Ident::new("_test", Span::call_site())),
            ]),
        );

        assert_token_stream_equality(
            TokenStream::from_str("!\"te_st\"").unwrap(),
            TokenStream::from_iter(vec![
                TokenTree::Punct(Punct::new('!', Spacing::Alone)),
                TokenTree::Literal(Literal::string("te_st")),
            ]),
        );

        assert_token_stream_equality(
            TokenStream::from_str("!42a").unwrap(),
            TokenStream::from_iter(vec![
                TokenTree::Punct(Punct::new('!', Spacing::Alone)),
                TokenTree::Literal(Literal::u32_unsuffixed(42)),
                TokenTree::Ident(Ident::new("a", Span::call_site())),
            ]),
        );

        assert_token_stream_equality(
            TokenStream::from_str("!()").unwrap(),
            TokenStream::from_iter(vec![
                TokenTree::Punct(Punct::new('!', Spacing::Alone)),
                TokenTree::Group(Group::new(Delimiter::Parenthesis, TokenStream::new())),
            ]),
        );

        assert_token_stream_equality(
            TokenStream::from_str("(!)").unwrap(),
            TokenStream::from(TokenTree::Group(Group::new(
                Delimiter::Parenthesis,
                TokenStream::from(TokenTree::Punct(Punct::new('!', Spacing::Alone))),
            ))),
        );

        assert_token_stream_equality(
            TokenStream::from_str("\"\" \"String\" 42").unwrap(),
            TokenStream::from_iter(vec![
                TokenTree::Literal(Literal::string("")),
                TokenTree::Literal(Literal::string("String")),
                TokenTree::Literal(Literal::u32_unsuffixed(42)),
            ]),
        );

        assert_token_stream_equality(
            TokenStream::from_str("([{Test_}])").unwrap(),
            TokenStream::from(TokenTree::Group(Group::new(
                Delimiter::Parenthesis,
                TokenStream::from(TokenTree::Group(Group::new(
                    Delimiter::Bracket,
                    TokenStream::from(TokenTree::Group(Group::new(
                        Delimiter::Brace,
                        TokenStream::from(TokenTree::Ident(Ident::new("Test_", Span::call_site()))),
                    ))),
                ))),
            ))),
        );

        assert_token_stream_equality(
            TokenStream::from_str("()").unwrap(),
            TokenStream::from(TokenTree::Group(Group::new(
                Delimiter::Parenthesis,
                TokenStream::new(),
            ))),
        );

        assert!(
            TokenStream::from_str("(")
                .unwrap_err()
                .to_string()
                .starts_with("Expected closing delimiter")
        );

        assert!(
            TokenStream::from_str("(]")
                .unwrap_err()
                .to_string()
                .starts_with("Found closing delimiter")
        );

        assert!(
            TokenStream::from_str("}")
                .unwrap_err()
                .to_string()
                .starts_with("Found closing delimiter")
        );

        assert_eq!(
            TokenStream::from_str("\"")
                .unwrap_err()
                .to_string()
                .as_str(),
            "Expected closing quotation mark"
        );
    }

    #[test]
    fn test_token_stream_display() {
        // Testing the empty stream.
        let stream = TokenStream::new();
        assert_eq!(stream.to_string(), "");

        // Testing multiple punctuation.
        let stream = TokenStream::from_iter(vec![
            TokenTree::Punct(Punct::new('.', Spacing::Alone)),
            TokenTree::Punct(Punct::new('=', Spacing::Joint)),
            TokenTree::Punct(Punct::new('>', Spacing::Alone)),
            TokenTree::Punct(Punct::new('!', Spacing::Joint)),
        ]);
        assert_eq!(stream.to_string(), ". => !");

        let mut failing_write_recipient = FailingWriteRecipient {
            remaining_writes: 0,
        };
        let stream = TokenStream::new();
        fmt::write(&mut failing_write_recipient, format_args!("{stream}")).unwrap();

        let mut failing_write_recipient = FailingWriteRecipient {
            remaining_writes: 0,
        };
        let stream = TokenStream::from(TokenTree::Ident(Ident::new("Test", Span::call_site())));
        fmt::write(&mut failing_write_recipient, format_args!("{stream}")).unwrap_err();

        let mut failing_write_recipient = FailingWriteRecipient {
            remaining_writes: 1,
        };
        let stream = TokenStream::from_iter(vec![
            TokenTree::Punct(Punct::new('.', Spacing::Alone)),
            TokenTree::Punct(Punct::new('!', Spacing::Alone)),
        ]);
        fmt::write(&mut failing_write_recipient, format_args!("{stream}")).unwrap_err();
    }

    #[test]
    fn test_token_tree_display() {
        // Testing ident.
        let tree = TokenTree::Ident(Ident::new("", Span::call_site()));
        assert_eq!(tree.to_string(), "");
        let tree = TokenTree::Ident(Ident::new("Hello", Span::call_site()));
        assert_eq!(tree.to_string(), "Hello");

        // Testing punct.
        let tree = TokenTree::Punct(Punct::new('.', Spacing::Alone));
        assert_eq!(tree.to_string(), ".");
        let tree = TokenTree::Punct(Punct::new('.', Spacing::Joint));
        assert_eq!(tree.to_string(), ".");

        // Testing literal.
        let tree = TokenTree::Literal(Literal::string(""));
        assert_eq!(tree.to_string(), "\"\"");
        let tree = TokenTree::Literal(Literal::string("Hello"));
        assert_eq!(tree.to_string(), "\"Hello\"");
        let tree = TokenTree::Literal(Literal::u32_unsuffixed(42));
        assert_eq!(tree.to_string(), "42");

        // Testing group.
        let tree = TokenTree::Group(Group::new(
            Delimiter::Parenthesis,
            TokenStream::from_iter(vec![
                TokenTree::Literal(Literal::string("Test")),
                TokenTree::Punct(Punct::new('.', Spacing::Joint)),
                TokenTree::Ident(Ident::new("Ident", Span::call_site())),
            ]),
        ));
        assert_eq!(tree.to_string(), "(\"Test\" .Ident)");
    }

    #[test]
    fn test_group_display() {
        let tree = TokenTree::Group(Group::new(
            Delimiter::Parenthesis,
            TokenStream::from(TokenTree::Ident(Ident::new("Test", Span::call_site()))),
        ));
        assert_eq!(tree.to_string(), "(Test)");

        let tree = TokenTree::Group(Group::new(
            Delimiter::Brace,
            TokenStream::from(TokenTree::Ident(Ident::new("Test", Span::call_site()))),
        ));
        assert_eq!(tree.to_string(), "{Test}");

        let tree = TokenTree::Group(Group::new(
            Delimiter::Bracket,
            TokenStream::from(TokenTree::Ident(Ident::new("Test", Span::call_site()))),
        ));
        assert_eq!(tree.to_string(), "[Test]");

        let tree = TokenTree::Group(Group::new(
            Delimiter::None,
            TokenStream::from(TokenTree::Ident(Ident::new("Test", Span::call_site()))),
        ));
        assert_eq!(tree.to_string(), "Test");
    }

    struct FailingWriteRecipient {
        remaining_writes: usize,
    }

    impl Write for FailingWriteRecipient {
        fn write_str(&mut self, _s: &str) -> fmt::Result {
            if self.remaining_writes == 0 {
                Err(fmt::Error)
            } else {
                self.remaining_writes -= 1;
                Ok(())
            }
        }
    }

    pub fn assert_token_stream_equality(left: TokenStream, right: TokenStream) {
        let mut right = right.into_iter();
        for token_tree in left.into_iter() {
            assert_token_tree_equality(token_tree, right.next().unwrap());
        }
        assert!(right.next().is_none());
    }

    fn assert_token_tree_equality(left: TokenTree, right: TokenTree) {
        match &left {
            TokenTree::Group(left_group) => {
                if let TokenTree::Group(right_group) = right {
                    assert_eq!(left_group.delimiter(), right_group.delimiter());
                    assert_token_stream_equality(left_group.stream(), right_group.stream());
                } else {
                    panic!("Got {:?} on left and {:?} on right", left, right);
                }
            }
            TokenTree::Ident(left_ident) => {
                if let TokenTree::Ident(right_ident) = right {
                    assert_eq!(left_ident.to_string(), right_ident.to_string());
                } else {
                    panic!("Got {:?} on left and {:?} on right", left, right);
                }
            }
            TokenTree::Punct(left_punct) => {
                if let TokenTree::Punct(right_punct) = right {
                    assert_eq!(left_punct.as_char(), right_punct.as_char());
                    assert_eq!(left_punct.spacing(), right_punct.spacing());
                } else {
                    panic!("Got {:?} on left and {:?} on right", left, right);
                }
            }
            TokenTree::Literal(left_literal) => {
                if let TokenTree::Literal(right_literal) = right {
                    assert_eq!(left_literal.to_string(), right_literal.to_string());
                } else {
                    panic!("Got {:?} on left and {:?} on right", left, right);
                }
            }
        }
    }

    #[test]
    fn test_asserting_token_tree_equality() {
        let cases = [
            TokenTree::Group(Group::new(Delimiter::Parenthesis, TokenStream::new())),
            TokenTree::Ident(Ident::new("Test", Span::call_site())),
            TokenTree::Punct(Punct::new('a', Spacing::Alone)),
            TokenTree::Literal(Literal::string("test")),
        ];
        for case in cases {
            std::panic::catch_unwind(|| {
                assert_token_tree_equality(
                    case,
                    TokenTree::Group(Group::new(
                        Delimiter::Parenthesis,
                        TokenStream::from(TokenTree::Punct(Punct::new('a', Spacing::Alone))),
                    )),
                );
            })
            .unwrap_err();
        }
        std::panic::catch_unwind(|| {
            assert_token_tree_equality(
                TokenTree::Group(Group::new(
                    Delimiter::Parenthesis,
                    TokenStream::from(TokenTree::Punct(Punct::new('a', Spacing::Alone))),
                )),
                TokenTree::Ident(Ident::new("Test", Span::call_site())),
            )
        })
        .unwrap_err();
    }
}
