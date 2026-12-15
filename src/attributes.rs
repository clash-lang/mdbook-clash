use anyhow::{bail, Result};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::PathBuf;

enum ParseState {
    Idle, // waiting for key to start
    Key(String), // in key
    KeyEq(String), // after key, waiting for value to start
    Value(String,String), // unquoted value
    QuotedValue(String,String,bool), // quoted value
    ToIdle, // after value, expects whitespace
}

#[derive(Debug)]
pub(crate) struct RawAttributes(HashMap<String,String>);

impl ParseState {
    fn update(&mut self, c:char) -> Result<Option<(String,String)>> {
        let state = std::mem::replace(self, ParseState::Idle);
        
        let (new_state,res) = if c.is_whitespace() {
            match state {
                ParseState::Idle => (ParseState::Idle, None),
                ParseState::Key(k) => (ParseState::Idle, Some((k,"true".to_string()))),
                ParseState::KeyEq(_) => {
                    bail!("Expected value, not whitespace")
                }
                ParseState::Value(k,v) => (ParseState::Idle, Some((k,v))),
                ParseState::QuotedValue(k,mut v,_) => {
                    v.push(c);
                    (ParseState::QuotedValue(k,v,false), None)
                }
                ParseState::ToIdle => (ParseState::Idle, None),
            }
        } else {
            match state {
                ParseState::Idle => {
                    *self = ParseState::Key(String::new());
                    return self.update(c)
                }
                ParseState::Key(mut k) => {
                    if c=='=' {
                        (ParseState::KeyEq(k), None)
                    } else if c.is_ascii_alphanumeric() || c=='_' || c=='-' {
                        k.push(c);
                        (ParseState::Key(k), None)
                    } else {
                        bail!("Found illegal character {c} in key")
                    }
                }
                ParseState::KeyEq(k) => {
                    if c=='"' {
                        (ParseState::QuotedValue(k,String::new(),false), None)
                    } else {
                        *self = ParseState::Value(k,String::new());
                        return self.update(c)
                    }
                }
                ParseState::Value(k,mut v) => {
                    if c.is_ascii_alphanumeric() || c=='_' || c=='-' {
                        v.push(c);
                        (ParseState::Value(k,v), None)
                    } else {
                        bail!("Found illegal character {c} in unquoted value")
                    }
                }
                ParseState::QuotedValue(k,mut v,esc) => {
                    if esc {
                        v.push(c);
                        (ParseState::QuotedValue(k,v,false), None)
                    } else if c=='\\' {
                        (ParseState::QuotedValue(k,v,true), None)
                    } else if c=='"' {
                        (ParseState::ToIdle, Some((k,v)))
                    } else {
                        v.push(c);
                        (ParseState::QuotedValue(k,v,esc), None)
                    }
                }
                ParseState::ToIdle => {
                    bail!("Expected whitespace after quoted value")
                }
            }
        };
        *self = new_state;
        Ok(res)
    }
}

pub(crate) fn parse_attributes(s: &str) -> Result<RawAttributes> {
    let mut state = ParseState::Idle;
    let mut kvs = vec![];
    
    for c in s.chars() {
        match state.update(c)? {
            Some(kv)=>kvs.push(kv),
            _=>{}
        }
    }
    match state.update(' ')? {
        Some(kv)=>kvs.push(kv),
        _=>{}
    }
    
    match state {
        ParseState::Idle => {}
        _ => {
            bail!("Attributes left unfinished")
        }
    }
    
    let mut map = HashMap::new();
    for (k,v) in kvs {
        match map.entry(k.to_lowercase()) {
            Entry::Vacant(entry) => {entry.insert(v);},
            Entry::Occupied(entry) => {
                bail!("Key {} assigned multiple times",entry.key())
            }
        }
    }
    Ok(RawAttributes(map))
}

impl RawAttributes {
    pub(crate) fn extract<T: ValFromStr>(&mut self, key: &str) -> Result<Option<T>> {
        self.0.remove(key).map(|s| T::vfrom(&s)).transpose()
    }
    pub(crate) fn assert_empty(&self) -> Result<()> {
        for k in self.0.keys() {
            bail!("Unknown key {k}")
        }
        Ok(())
    }
}

pub(crate) trait ValFromStr {
    fn vfrom(x:&str) -> Result<Self> where Self: Sized;
}


impl ValFromStr for String {
    fn vfrom(s:&str) -> Result<String> {
        Ok(s.to_string())
    }
}

impl ValFromStr for bool {
    fn vfrom(b:&str) -> Result<bool> {
        match b {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => bail!("Invalid boolean {b}"),
        }
    }
}

impl ValFromStr for u32 {
    fn vfrom(s:&str) -> Result<u32> {
        Ok(s.parse::<u32>()?)
    }
}

impl ValFromStr for PathBuf {
    fn vfrom(s:&str) -> Result<PathBuf> {
        Ok(PathBuf::from(s.trim()))
    }
}

impl<T: ValFromStr> ValFromStr for Vec<T> {
    fn vfrom(s:&str) -> Result<Vec<T>> {
        Ok(if s.is_empty() {
            vec![]
        } else {
            s.split(';')
                .map(|x| x.trim())
                .filter(|x| !x.is_empty())
                .map(|x| T::vfrom(x))
                .collect::<Result<Vec<T>>>()?
        })
    }
}


pub(crate) fn simple_list(s:&str) -> Vec<String> {
    let s0 = s.replace(';'," ").replace(','," ");
    let s = s0.trim(); // allow separation by ; or , too
    if s.is_empty() {
        vec![]
    } else {
        s.split_whitespace()
            .filter(|x| !x.is_empty())
            .map(|x| x.to_string())
            .collect::<Vec<_>>()
    }
}



// fn parse(s: &str) -> Result<(bool,HashMap<String,String>),String> {
//     let mut attr = parse_attributes(s)?;
    
//     println!("{attr:?}");
    
//     let hidden = attr.get_val("hidden")?.unwrap_or(false);
//     let words = attr.get_val("y")?.unwrap_or(vec![]);
    
//     println!("{words:?}");
    
//     Ok((hidden,attr))
// }

// fn main() {
//     let res = parse("hidden x=5 y=\"Hello World\" z=\"quote:\\\"\"");
//     println!("{res:?}")
// }
