//! Vendor keyboard-layout XML loader for the native keyboard preview.

use roxmltree::Document;

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct Key {
    pub index: usize,
    pub name: String,
    pub desc: String,
    pub code: u32,
    pub rect: [f32; 4], // left, top, width, height in the vendor canvas
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub keys: Vec<Key>,
}

fn normalize_attrs(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    for (index, ch) in chars.iter().enumerate() {
        out.push(*ch);
        if *ch == '"'
            && chars
                .get(index + 1)
                .is_some_and(|next| next.is_ascii_alphabetic())
        {
            // Only insert a separator when the text after the quote is the
            // next attribute name (contains '=' before the next quote/tag
            // end), not when the quote starts an attribute value such as "Esc".
            let rest: String = chars[index + 1..]
                .iter()
                .take_while(|next| !matches!(**next, '"' | ' ' | '>' | '/'))
                .collect();
            if rest.contains('=') {
                out.push(' ');
            }
        }
    }
    out
}

pub fn load(profile_key: &str) -> Option<Layout> {
    let xml = match profile_key {
        "k61se" => include_str!("../app/K61SE-keyboard.xml"),
        "k87se-1980" => include_str!("../app/layouts/K87SE-1980-keyboard.xml"),
        _ => include_str!("../app/layouts/K87-1980-keyboard.xml"),
    };
    let normalized = normalize_attrs(xml);
    let doc = Document::parse(&normalized).ok()?;
    let keyboard = doc
        .descendants()
        .find(|node| node.has_tag_name("Keyboard"))?;
    let width = keyboard.attribute("width")?.parse().ok()?;
    let height = keyboard.attribute("height")?.parse().ok()?;
    let mut keys = Vec::new();
    for node in doc.descendants().filter(|node| node.has_tag_name("key")) {
        let Some(name) = node.attribute("name") else {
            continue;
        };
        let Ok(left) = node.attribute("rect_left").unwrap_or("0").parse::<f32>() else {
            continue;
        };
        let Ok(top) = node.attribute("rect_top").unwrap_or("0").parse::<f32>() else {
            continue;
        };
        let Ok(w) = node.attribute("rect_width").unwrap_or("0").parse::<f32>() else {
            continue;
        };
        let Ok(h) = node.attribute("rect_height").unwrap_or("0").parse::<f32>() else {
            continue;
        };
        let Ok(index) = node.attribute("key_index").unwrap_or("0").parse::<usize>() else {
            continue;
        };
        keys.push(Key {
            index,
            name: name.to_owned(),
            desc: node.attribute("desc").unwrap_or(name).to_owned(),
            code: node
                .attribute("code")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0),
            rect: [left, top, w, h],
        });
    }
    Some(Layout {
        width,
        height,
        keys,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_both_vendor_layouts() {
        let k61 = load("k61se").unwrap();
        let k87 = load("k87-1980").unwrap();
        assert_eq!(k61.keys.len(), 61);
        assert_eq!(k87.keys.len(), 87);
        assert!(k87.keys.iter().any(|key| key.name == "Esc"));
    }
}
