//! Here we are defining custom code to turn our tokens into parsed syntax.
//! We could easily do this using an off-the-shelf crate, such as `syn`.
//! However, this is a good learning experience, and I am trying to keep the number of crates
//! required to an absolute minimum (for fun and learning).
//! This will only focus on what syntax I am actually using in my macros, and will be expanded as
//! that grows.
//! One benefit of doing things this way is that I can also directly use any modifications to the
//! AST I made in the token tree.

use crate::tokens::{self, Delimiter, Ident, Literal, TokenStream, TokenTree};
use std::iter::Peekable;

pub struct Items {
    tokens: Peekable<tokens::IntoIter>,
}

impl Items {
    pub fn new(tokens: TokenStream) -> Self {
        Items {
            tokens: tokens.into_iter().peekable(),
        }
    }
}

impl Iterator for Items {
    type Item = Item;

    fn next(&mut self) -> Option<Self::Item> {
        let attributes = get_attributes(&mut self.tokens);
        self.tokenise_item(attributes)
    }
}

#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub enum Item {
    Enum(Enum),
    XmlEnum(XmlEnum),
    Struct(Struct),
    DataStruct(DataStruct),
    ImplBlock(ImplBlock),
}

impl Item {
    pub fn attributes(&self) -> Option<&Vec<TokenStream>> {
        match self {
            Item::Enum(item) => Some(item.attributes()),
            Item::XmlEnum(item) => Some(item.attributes()),
            Item::Struct(item) => Some(item.attributes()),
            Item::DataStruct(_) => None,
            Item::ImplBlock(item) => Some(item.attributes()),
        }
    }
}

#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Enum {
    attributes: Vec<TokenStream>,
    name: Ident,
    elements: Vec<EnumElement>,
}

impl Enum {
    pub fn attributes(&self) -> &Vec<TokenStream> {
        &self.attributes
    }
}

#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub struct EnumElement {
    attributes: Vec<TokenStream>,
    name: Ident,
    element_type: Option<TokenStream>,
}

#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub struct XmlEnum {
    attributes: Vec<TokenStream>,
    name: Ident,
    elements: Vec<XmlEnumElement>,
}

impl XmlEnum {
    pub fn attributes(&self) -> &Vec<TokenStream> {
        &self.attributes
    }
}

#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub struct XmlEnumElement {
    attributes: Vec<TokenStream>,
    name: Ident,
    xml_name: Option<Literal>,
}

#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Struct {
    attributes: Vec<TokenStream>,
    name: Ident,
    elements: Vec<StructElement>,
}

impl Struct {
    pub fn attributes(&self) -> &Vec<TokenStream> {
        &self.attributes
    }
}

#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub struct StructElement {
    attributes: Vec<TokenStream>,
    visibility: TokenStream,
    name: Ident,
    element_type: TokenStream,
}

#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub struct DataStruct {
    name: Ident,
    enum_name: Ident,
    identifier: Ident, //TODO assess if this is needed.
    elements: Vec<DataStructElement>,
}

#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub struct DataStructElement {
    attributes: Vec<TokenStream>,
    name: Ident,
    element_type: TokenStream, //TODO check if String is how I should be storing types.
}

impl TryFrom<StructElement> for DataStructElement {
    type Error = ();

    fn try_from(value: StructElement) -> Result<Self, Self::Error> {
        if value.visibility.is_empty() {
            Err(())
        } else {
            Ok(DataStructElement {
                attributes: value.attributes,
                name: value.name,
                element_type: value.element_type,
            })
        }
    }
}

#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub struct ImplBlock {
    attributes: Vec<TokenStream>,
    type_implemented_on: Ident,
    tokens: TokenStream,
}

impl ImplBlock {
    pub fn attributes(&self) -> &Vec<TokenStream> {
        &self.attributes
    }
}

type PeekableTokenStream = Peekable<tokens::IntoIter>;

impl Items {
    fn tokenise_item(&mut self, attributes: Vec<TokenStream>) -> Option<Item> {
        match self.tokens.next()? {
            TokenTree::Ident(ident) => match ident.to_string().as_str() {
                "enum" => Some(Item::Enum(self.tokenise_enum(attributes))),
                "xml" => Some(Item::XmlEnum(self.tokenise_xml_enum(attributes))),
                "struct" => Some(Item::Struct(self.tokenise_struct(attributes))),
                "data" => {
                    assert!(attributes.is_empty());
                    Some(Item::DataStruct(self.tokenise_data_struct()))
                },
                "impl" => Some(Item::ImplBlock(self.tokenise_impl_block(attributes))),
                other => panic!("unexpected root level identifier found: {}", other),
            },
            other => panic!("unexpected token tree found: {}", other.to_string()),
        }
    }

    fn tokenise_enum(&mut self, attributes: Vec<TokenStream>) -> Enum {
        let name = get_ident(&mut self.tokens);
        let mut inner_tokens = expect_group(&mut self.tokens, Delimiter::Brace);
        let mut elements = Vec::new();
        while inner_tokens.peek().is_some() {
            let element_attributes = get_attributes(&mut inner_tokens);
            let element_name = get_ident(&mut inner_tokens);
            let element_type = match inner_tokens.next() {
                None => None,
                Some(TokenTree::Punct(p)) if p == ',' => None,
                Some(TokenTree::Group(group)) => {
                    if group.delimiter() != Delimiter::Parenthesis {
                        panic!("invalid end of enum element, found \"{}\"", group)
                    }
                    match inner_tokens.next() {
                        None => {}
                        Some(TokenTree::Punct(p)) if p == ',' => {}
                        Some(other) => panic!("invalid end of enum element, found \"{}\"", other),
                    }
                    Some(group.stream())
                }
                Some(other) => panic!("invalid end of enum element, found \"{}\"", other),
            };
            elements.push(EnumElement {
                attributes: element_attributes,
                name: element_name,
                element_type,
            });
        }
        Enum {
            attributes,
            name,
            elements,
        }
    }

    fn tokenise_xml_enum(&mut self, attributes: Vec<TokenStream>) -> XmlEnum {
        expect_ident(&mut self.tokens, "enum");
        let name = get_ident(&mut self.tokens);
        let mut inner_tokens = expect_group(&mut self.tokens, Delimiter::Brace);
        let mut elements = Vec::new();
        while inner_tokens.peek().is_some() {
            let element_attributes = get_attributes(&mut inner_tokens);
            let element_name = get_ident(&mut inner_tokens);
            let element_xml_name = match inner_tokens.next() {
                None => None,
                Some(TokenTree::Punct(p)) if p == ',' => None,
                Some(TokenTree::Punct(p)) if p == ':' => {
                    let xml_name = get_literal(&mut inner_tokens);
                    match inner_tokens.next() {
                        None => {}
                        Some(TokenTree::Punct(p)) if p == ',' => {}
                        Some(other) => {
                            panic!("invalid end of xml enum element, found \"{}\"", other,)
                        }
                    }
                    Some(xml_name)
                }
                Some(other) => panic!("invalid end of xml enum element, found \"{}\"", other),
            };
            elements.push(XmlEnumElement {
                attributes: element_attributes,
                name: element_name,
                xml_name: element_xml_name,
            });
        }
        XmlEnum {
            attributes,
            name,
            elements,
        }
    }

    fn tokenise_struct(&mut self, attributes: Vec<TokenStream>) -> Struct {
        let name = get_ident(&mut self.tokens);
        let mut inner_tokens = expect_group(&mut self.tokens, Delimiter::Brace);
        let mut elements = Vec::new();
        while let Some(element) = get_struct_element(&mut inner_tokens) {
            elements.push(element);
        }
        Struct {
            attributes,
            name,
            elements,
        }
    }

    fn tokenise_data_struct(&mut self) -> DataStruct {
        expect_ident(&mut self.tokens, "enum");
        let name = get_ident(&mut self.tokens);
        expect_ident(&mut self.tokens, "for");
        let enum_name = get_ident(&mut self.tokens);
        expect_ident(&mut self.tokens, "as");
        let identifier = get_ident(&mut self.tokens);
        let mut inner_tokens = expect_group(&mut self.tokens, Delimiter::Brace);
        let mut elements = Vec::new();
        while let Some(element) = get_struct_element(&mut inner_tokens) {
            elements.push(
                DataStructElement::try_from(element)
                    .expect("data struct elements cannot have visibility"),
            );
        }
        DataStruct {
            name,
            enum_name,
            identifier,
            elements,
        }
    }

    fn tokenise_impl_block(&mut self, attributes: Vec<TokenStream>) -> ImplBlock {
        let type_implemented_on = get_ident(&mut self.tokens);
        let tokens = expect_group(&mut self.tokens, Delimiter::Brace).collect();
        ImplBlock {
            attributes,
            type_implemented_on,
            tokens,
        }
    }
}

fn get_struct_element(tokens: &mut PeekableTokenStream) -> Option<StructElement> {
    if tokens.peek().is_none() {
        return None;
    }
    let element_attributes = get_attributes(tokens);
    let possible_visibility = get_ident(tokens);
    let (visibility, element_name) = match possible_visibility.to_string().as_str() {
        "pub" => match tokens.next() {
            Some(TokenTree::Group(group)) => (
                vec![
                    TokenTree::Ident(possible_visibility),
                    TokenTree::Group(group),
                ]
                .into_iter()
                .collect(),
                get_ident(tokens),
            ),
            Some(TokenTree::Ident(ident)) => (
                TokenStream::from(TokenTree::Ident(possible_visibility)),
                ident,
            ),
            Some(other) => panic!("unexpected token found in struct: {}", other),
            None => panic!("unexpected end of stream"),
        },
        _ => (TokenStream::new(), possible_visibility),
    };
    let element_type = expect_group(tokens, Delimiter::Parenthesis).collect();
    match tokens.next() {
        None => {}
        Some(TokenTree::Punct(p)) if p == ',' => {}
        Some(other) => panic!("invalid end of struct element, found \"{}\"", other),
    }
    Some(StructElement {
        attributes: element_attributes,
        visibility,
        name: element_name,
        element_type,
    })
}

fn get_attributes(tokens: &mut PeekableTokenStream) -> Vec<TokenStream> {
    let mut attributes = Vec::new();
    loop {
        match tokens.peek() {
            Some(TokenTree::Punct(punct)) => match punct.as_char() {
                '#' => {
                    tokens.next();
                    let Some(TokenTree::Group(group)) = tokens.next() else {
                        panic!("# character found without a following attribute");
                    };
                    if group.delimiter() != Delimiter::Bracket {
                        panic!("invalid delimiter for attribute, found \"{}\"", group)
                    }
                    attributes.push(group.stream());
                }
                _ => return attributes,
            },
            _ => return attributes,
        }
    }
}

fn get_ident(tokens: &mut PeekableTokenStream) -> Ident {
    let Some(result) = tokens.next() else {
        panic!("expected ident but found end of stream");
    };
    let TokenTree::Ident(result) = result else {
        panic!("expected ident but found \"{}\"", result.to_string());
    };
    result
}

fn get_literal(tokens: &mut PeekableTokenStream) -> Literal {
    let Some(result) = tokens.next() else {
        panic!("expected literal but found end of stream");
    };
    let TokenTree::Literal(result) = result else {
        panic!("expected literal but found \"{}\"", result.to_string());
    };
    result
}

fn expect_group(tokens: &mut PeekableTokenStream, delimiter: Delimiter) -> PeekableTokenStream {
    let Some(result) = tokens.next() else {
        panic!("expected group but found end of stream");
    };
    let TokenTree::Group(result) = result else {
        panic!("expected group but found \"{}\"", result.to_string());
    };
    if result.delimiter() != delimiter {
        panic!("expected delimiter of {:?} but found {:?}", delimiter, result.delimiter())
    }
    result.stream().into_iter().peekable()
}

fn expect_ident(tokens: &mut PeekableTokenStream, value: &str) {
    let Some(result) = tokens.next() else {
        panic!("expected ident but found end of stream");
    };
    let TokenTree::Ident(result) = result else {
        panic!("expected ident but found \"{}\"", result.to_string());
    };
    if result.to_string() != value {
        panic!("expected ident \"{}\", but got \"{}\"", value, result.to_string())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use super::tokens::tests::ident;
    use std::str::FromStr;

    mod non_panicking {
        use super::*;

        #[test]
        fn test_tokenising_enum() {
            let mut test1 = Items::new(TokenStream::from_str("
                #[derive(TestAttribute1, TestAttribute2)]
                #[more]
                enum Test1 {
                    #[TestAttribute3 = value]
                    element1(type),
                    element2,
                }
            ").unwrap());

            assert_eq!(
                test1.next().unwrap(),
                Item::Enum(Enum {
                    attributes: vec![
                        TokenStream::from_str("derive(TestAttribute1, TestAttribute2)").unwrap(),
                        TokenStream::from_str("more").unwrap(),
                    ],
                    name: ident("Test1"),
                    elements: vec![
                        EnumElement {
                            attributes: vec![TokenStream::from_str("TestAttribute3 = value").unwrap()],
                            name: ident("element1"),
                            element_type: Some(TokenStream::from_str("type").unwrap()),
                        },
                        EnumElement {
                            attributes: Vec::new(),
                            name: ident("element2"),
                            element_type: None,
                        },
                    ],
                }),
            );
            assert!(test1.next().is_none());

            let mut test2 = Items::new(TokenStream::from_str("
                enum Test2 {
                    element3,
                    #[TestAttribute4 = value]
                    element4(complex type!)
                }
            ").unwrap());

            assert_eq!(
                test2.next().unwrap(),
                Item::Enum(Enum {
                    attributes: Vec::new(),
                    name: ident("Test2"),
                    elements: vec![
                        EnumElement {
                            attributes: Vec::new(),
                            name: ident("element3"),
                            element_type: None
                        },
                        EnumElement {
                            attributes: vec![TokenStream::from_str("TestAttribute4 = value").unwrap()],
                            name: ident("element4"),
                            element_type: Some(TokenStream::from_str("complex type!").unwrap()),
                        },
                    ],
                }),
            );
            assert!(test2.next().is_none());

            let mut test3 = Items::new(TokenStream::from_str("
                #[derive(TestAttribute5)]
                enum Test3 {}
            ").unwrap());

            assert_eq!(
                test3.next().unwrap(),
                Item::Enum(Enum {
                    attributes: vec![TokenStream::from_str("derive(TestAttribute5)").unwrap()],
                    name: ident("Test3"),
                    elements: Vec::new(),
                }),
            );
            assert!(test3.next().is_none());
        }

        #[test]
        fn test_tokenising_xml_enum() {
            let mut test1 = Items::new(TokenStream::from_str("
                #[derive(TestAttribute1, TestAttribute2)]
                #[more]
                xml enum Test1 {
                    #[TestAttribute3 = value]
                    element1: \"name\",
                    element2
                }
            ").unwrap());

            assert_eq!(
                test1.next().unwrap(),
                Item::XmlEnum(XmlEnum {
                    attributes: vec![
                        TokenStream::from_str("derive(TestAttribute1, TestAttribute2)").unwrap(),
                        TokenStream::from_str("more").unwrap(),
                    ],
                    name: ident("Test1"),
                    elements: vec![
                        XmlEnumElement {
                            attributes: vec![TokenStream::from_str("TestAttribute3 = value").unwrap()],
                            name: ident("element1"),
                            xml_name: Some(Literal::string("type")),
                        },
                        XmlEnumElement {
                            attributes: Vec::new(),
                            name: ident("element2"),
                            xml_name: None,
                        },
                    ],
                }),
            );
            assert!(test1.next().is_none());

            let mut test2 = Items::new(TokenStream::from_str("
                xml enum Test2 {
                    element3,
                    #[TestAttribute4 = value]
                    element4: "name2",
                }
            ").unwrap());

            assert_eq!(
                test2.next().unwrap(),
                Item::Enum(Enum {
                    attributes: Vec::new(),
                    name: ident("Test2"),
                    elements: vec![
                        XmlEnumElement {
                            attributes: Vec::new(),
                            name: ident("element3"),
                            xml_name: None
                        },
                        XmlEnumElement {
                            attributes: vec![TokenStream::from_str("TestAttribute4 = value").unwrap()],
                            name: ident("element4"),
                            xml_name: Some(Literal::string("name2")),
                        },
                    ],
                }),
            );
            assert!(test2.next().is_none());

            let mut test3 = Items::new(TokenStream::from_str("
                #[derive(TestAttribute5)]
                enum Test3 {}
            ").unwrap());

            assert_eq!(
                test3.next().unwrap(),
                Item::Enum(Enum {
                    attributes: vec![TokenStream::from_str("derive(TestAttribute5)").unwrap()],
                    name: ident("Test3"),
                    elements: Vec::new(),
                }),
            );
            assert!(test3.next().is_none());
        }
    }

    mod panicking {
        use super::*;

        #[test]
        fn test_failing_enum() {
            let tests = [
                ("enum", "expected ident but found end of stream"),
                ("enum !", "expected ident but found \"!\""),
                ("enum name", "expected group but found end of stream"),
                ("enum name !", "expected group but found \"!\""),
                ("enum name []", "expected delimiter of Brace but found Bracket"),
                ("enum name {!}", "expected ident but found \"!\""),
                ("enum name {element1 element2}", "invalid end of enum element, found \"element2\""),
                ("enum name {element1[type]}", "invalid end of enum element, found \"[type]\""),
                ("enum name {element1!}", "invalid end of enum element, found \"!\""),
                ("enum name {element1(type)! element2}", "invalid end of enum element, found \"!\""),
                ("enum name {element1(type) other}", "invalid end of enum element, found \"other\""),
            ];

            for (test, error) in tests {
                check_error(|| { Items::new(TokenStream::from_str(test).unwrap()).next(); }, error)
            }
        }

        #[track_caller]
        fn check_error(closure: impl FnOnce() + std::panic::UnwindSafe, expected: &str) {
            let result = std::panic::catch_unwind(closure).unwrap_err();
            if let Some(&inner_str) = result.downcast_ref::<&str>() {
                // We may get &str if the panic takes no arguments.
                assert_eq!(inner_str, expected)
            } else {
                // Otherwise, we assume we have String
                assert_eq!(result.downcast_ref::<String>().unwrap(), expected)
            }
        }
    }
}