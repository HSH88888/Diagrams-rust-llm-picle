//! 아주 작은 JSON 읽기기 — 외부 크레이트 없이(std만) 비전 모델의 답과
//! 모델 파일 목록을 읽는다. 쓰기는 각 모듈이 문자열로 직접 한다.
//!
//! v2.0.0: Qwen3.5-4B 는 ```json 담요나 설명 문장을 섞어 내놓는다.
//! `extract_object` 가 문자열 안의 중괄호를 세지 않고 첫 번째 균형 잡힌
//! 객체 하나를 잘라 낸다.

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(kv) => kv.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// 점으로 이어진 경로(`a.b.c`)로도 찾는다.
    pub fn path(&self, p: &str) -> Option<&Value> {
        let mut cur = self;
        for part in p.split('.') {
            cur = cur.get(part)?;
        }
        Some(cur)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Num(n) => Some(*n),
            Value::Str(s) => s.trim().parse().ok(),
            _ => None,
        }
    }

    pub fn as_f32(&self) -> Option<f32> {
        self.as_f64().map(|n| n as f32)
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            Value::Num(n) => Some(*n != 0.0),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> Option<&Vec<Value>> {
        match self {
            Value::Arr(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_obj(&self) -> Option<&Vec<(String, Value)>> {
        match self {
            Value::Obj(kv) => Some(kv),
            _ => None,
        }
    }

    /// 배열이면 그대로, 스칼라면 한 칸짜리로 읽는다(모델이 가끔 값을 하나만 준다).
    pub fn list(&self) -> Vec<&Value> {
        match self {
            Value::Arr(a) => a.iter().collect(),
            _ => vec![self],
        }
    }
}

pub fn parse(src: &str) -> Option<Value> {
    let b: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    let v = value(&b, &mut i)?;
    skip_ws(&b, &mut i);
    Some(v)
}

/// 답글에서 첫 번째 균형 잡힌 `{ ... }` 하나를 잘라 낸다.
pub fn extract_object(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let start = text.find('{')?;
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    let mut k = start;
    while k < bytes.len() {
        let c = bytes[k];
        if in_str {
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if c == b'"' {
                in_str = false;
            }
        } else if c == b'"' {
            in_str = true;
        } else if c == b'{' {
            depth += 1;
        } else if c == b'}' {
            depth -= 1;
            if depth == 0 {
                // 바이트 위치를 문자 경계로 맞춘다 (UTF-8 안전)
                return text.get(start..k + 1);
            }
        }
        k += 1;
    }
    None
}

fn skip_ws(b: &[char], i: &mut usize) {
    while *i < b.len() && matches!(b[*i], ' ' | '\n' | '\r' | '\t') {
        *i += 1;
    }
}

fn value(b: &[char], i: &mut usize) -> Option<Value> {
    skip_ws(b, i);
    match *b.get(*i)? {
        '{' => obj(b, i),
        '[' => arr(b, i),
        '"' => string(b, i).map(Value::Str),
        't' => lit(b, i, "true", Value::Bool(true)),
        'f' => lit(b, i, "false", Value::Bool(false)),
        'n' => lit(b, i, "null", Value::Null),
        _ => number(b, i),
    }
}

fn lit(b: &[char], i: &mut usize, word: &str, v: Value) -> Option<Value> {
    for (k, c) in word.chars().enumerate() {
        if *b.get(*i + k)? != c {
            return None;
        }
    }
    *i += word.chars().count();
    Some(v)
}

fn obj(b: &[char], i: &mut usize) -> Option<Value> {
    *i += 1; // {
    let mut kv = Vec::new();
    loop {
        skip_ws(b, i);
        if *b.get(*i)? == '}' {
            *i += 1;
            return Some(Value::Obj(kv));
        }
        let k = string(b, i)?;
        skip_ws(b, i);
        if *b.get(*i)? != ':' {
            return None;
        }
        *i += 1;
        let v = value(b, i)?;
        kv.push((k, v));
        skip_ws(b, i);
        match *b.get(*i)? {
            ',' => *i += 1,
            '}' => {
                *i += 1;
                return Some(Value::Obj(kv));
            }
            _ => return None,
        }
    }
}

fn arr(b: &[char], i: &mut usize) -> Option<Value> {
    *i += 1; // [
    let mut out = Vec::new();
    loop {
        skip_ws(b, i);
        if *b.get(*i)? == ']' {
            *i += 1;
            return Some(Value::Arr(out));
        }
        out.push(value(b, i)?);
        skip_ws(b, i);
        match *b.get(*i)? {
            ',' => *i += 1,
            ']' => {
                *i += 1;
                return Some(Value::Arr(out));
            }
            _ => return None,
        }
    }
}

fn string(b: &[char], i: &mut usize) -> Option<String> {
    if *b.get(*i)? != '"' {
        return None;
    }
    *i += 1;
    let mut s = String::new();
    loop {
        let c = *b.get(*i)?;
        *i += 1;
        match c {
            '"' => return Some(s),
            '\\' => {
                let e = *b.get(*i)?;
                *i += 1;
                match e {
                    '"' => s.push('"'),
                    '\\' => s.push('\\'),
                    '/' => s.push('/'),
                    'b' => s.push('\u{8}'),
                    'f' => s.push('\u{c}'),
                    'n' => s.push('\n'),
                    'r' => s.push('\r'),
                    't' => s.push('\t'),
                    'u' => {
                        let mut cp = 0u32;
                        for _ in 0..4 {
                            let h = *b.get(*i)?;
                            *i += 1;
                            cp = cp * 16 + h.to_digit(16)?;
                        }
                        // 서로게이트 짝은 붙여서 읽는다 (한글은 영향 없음)
                        if (0xD800..0xDC00).contains(&cp) {
                            if *b.get(*i)? == '\\' && *b.get(*i + 1)? == 'u' {
                                *i += 2;
                                let mut lo = 0u32;
                                for _ in 0..4 {
                                    let h = *b.get(*i)?;
                                    *i += 1;
                                    lo = lo * 16 + h.to_digit(16)?;
                                }
                                if (0xDC00..0xE000).contains(&lo) {
                                    cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                                }
                            }
                        }
                        s.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                    }
                    _ => return None,
                }
            }
            c => s.push(c),
        }
    }
}

fn number(b: &[char], i: &mut usize) -> Option<Value> {
    let start = *i;
    if *b.get(*i)? == '-' || *b.get(*i)? == '+' {
        *i += 1;
    }
    let mut seen_dot = false;
    while let Some(c) = b.get(*i) {
        if c.is_ascii_digit() {
            *i += 1;
        } else if (*c == '.' || *c == 'e' || *c == 'E' || *c == '-' || *c == '+') && !seen_dot {
            seen_dot = *c == '.';
            *i += 1;
        } else {
            break;
        }
    }
    let s: String = b[start..*i].iter().collect();
    s.parse::<f64>().ok().map(Value::Num)
}

/// JSON 문자열 하나를 안전하게 만든다(제어문자는 공백).
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nested_objects() {
        let v = parse(r#"{"a":1,"b":{"c":[1,2,3],"d":"x"},"e":true}"#).unwrap();
        assert_eq!(v.path("b.c").unwrap().as_arr().unwrap().len(), 3);
        assert_eq!(v.path("b.d").unwrap().as_str(), Some("x"));
        assert_eq!(v.path("e").unwrap().as_bool(), Some(true));
        assert_eq!(v.path("a").unwrap().as_f32(), Some(1.0));
    }

    #[test]
    fn reads_korean_and_escapes() {
        let v = parse(r#"{"label":"변압기\n2호","note":"\"DS\""}"#).unwrap();
        assert_eq!(v.get("label").unwrap().as_str(), Some("변압기\n2호"));
        assert_eq!(v.get("note").unwrap().as_str(), Some("\"DS\""));
    }

    #[test]
    fn cuts_json_out_of_chatter() {
        let reply = "물론입니다. 아래는 판독 결과입니다.\n```json\n{\"components\":[{\"label\":\"DS\"}],\"flows\":[]}\n```\n도움이 되었길 바랍니다.";
        let cut = extract_object(reply).unwrap();
        let v = parse(cut).unwrap();
        assert_eq!(v.get("components").unwrap().as_arr().unwrap().len(), 1);
    }

    #[test]
    fn braces_inside_strings_do_not_confuse_the_cutter() {
        let reply = r#"{"title":"{모선} L1","n":1}"#;
        assert_eq!(extract_object(reply), Some(reply));
    }

    #[test]
    fn single_value_lists_read_as_one() {
        let v = parse(r#"{"x":7}"#).unwrap();
        assert_eq!(v.get("x").unwrap().list().len(), 1);
    }
}
