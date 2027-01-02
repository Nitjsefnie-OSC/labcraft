//! A zip dropped on the page alone, or chosen, opened as the folder it holds (ide.md 12): one that `Download` saved, or
//! a folder that another program zipped. Its central directory is judged whole before anything is unpacked (the format
//! of PKWARE's APPNOTE): no zip64, no encryption, stored or deflated entries, [`MAX_ENTRIES`] at most, each with a path
//! that stays in the folder. Then the files that [`folder::plan`] keeps are unpacked, as the page reads those of a folder,
//! with the same bounds on the bytes that come out, whatever size the zip says. Those bytes do not bound the time: deflate
//! can hold any number of blocks that give none. So the page unpacks a zip in a worker of its own, which it ends after
//! [`MAX_SECONDS`].

use std::io::Read as _;
use std::path::Path;

use flate2::read::DeflateDecoder;
use kit_i18n::{Said, says};

use labcraft_types::report::cut_text;

use crate::archive::{COMMENT, DEFLATED, MAX_ENTRIES, STORED, UTF8, plain};
use crate::folder::{self, Budget, MAX_CONFIG, MAX_READ};
use crate::protocol::{File, Folder};

/// The largest zip that the page takes *(proposed)*: it holds it whole while it unpacks it. Every project that the page
/// holds fits, its files being [`MAX_READ`] at most.
pub const MAX_ZIP: u64 = 2 * MAX_READ;
/// How long the page lets a zip be unpacked *(proposed)*.
pub const MAX_SECONDS: u32 = 10;

/// The signatures of the records, and the sizes of their fixed parts.
const LOCAL: (u64, u64) = (0x0403_4b50, 30);
const CENTRAL: (u64, u64) = (0x0201_4b50, 46);
const END: (u64, u64) = (0x0605_4b50, 22);
/// The record of zip64 that stands right before the end record.
const LOCATOR: (u64, u64) = (0x0706_4b50, 20);
/// Bits 0, 6 and 13 of the flags: encrypted, strongly encrypted, and a directory that is.
const ENCRYPTED: u64 = 1 | (1 << 6) | (1 << 13);
/// What a field of four bytes holds when zip64 has its value, and one of two bytes.
const IN_ZIP64: u64 = 0xFFFF_FFFF;
const IN_ZIP64_SHORT: u64 = 0xFFFF;
/// The folder that macOS adds to a zip, for what its disks keep beside the files.
const OF_MACOS: &str = "__MACOSX";
/// The upper half of code page 437, the names of a zip that does not say UTF-8.
const CP437: [char; 128] = [
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£',
    '¥', '₧', 'ƒ', 'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕', '╣',
    '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧', '╨', '╤', '╥', '╙', '╘', '╒', '╓',
    '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀', 'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩', '≡', '±', '≥', '≤',
    '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', '\u{a0}',
];

/// An entry, as the central directory lists it.
struct Member {
    /// From the folder that the zip holds, with `/`.
    path: String,
    /// As the zip writes it.
    name: Vec<u8>,
    is_folder: bool,
    method: u64,
    crc: u64,
    compressed: u64,
    size: u64,
    offset: u64,
}

/// The folder that the zip named `name` holds, and what the page must say of what it left out: the one folder that all
/// its entries are in, under the name of that folder, unless the zip says that its root is the project; else what the zip
/// holds, under the name of the zip. Or why it does not open.
pub fn open(name: &str, zip: &[u8]) -> Result<(Folder, Option<Said>), Said> {
    unpacked(name, zip).map_err(|why| does_not_open(name, why))
}

pub fn does_not_open(name: &str, why: Said) -> Said {
    says!("`{zip}` does not open: {why}", zip = name, why)
}

/// Why a zip of `size` bytes named `name` is not read at all, if it is not: over [`MAX_ZIP`].
pub fn too_large(name: &str, size: u64) -> Option<Said> {
    (size > MAX_ZIP)
        .then(|| says!("`{zip}` holds {size} bytes: the web page opens a zip of {limit} MiB at most", zip = name, size, limit = MAX_ZIP >> 20))
}

fn unpacked(name: &str, zip: &[u8]) -> Result<(Folder, Option<Said>), Said> {
    let (mut members, start, is_project) = directory(zip)?;
    let name = match one_root(&members).filter(|_| !is_project) {
        Some(root) => {
            let under = format!("{root}/");
            members.retain_mut(|member| {
                let path = member.path.strip_prefix(&under).map(str::to_owned);
                path.map(|path| member.path = path).is_some()
            });
            root
        }
        None => Path::new(name).file_stem().unwrap_or_default().to_string_lossy().into_owned(),
    };
    let (folders, held): (Vec<Member>, Vec<Member>) = members.into_iter().partition(|member| member.is_folder);
    let folders: Vec<String> = folders.into_iter().map(|member| member.path).collect();
    let paths: Vec<String> = held.iter().map(|member| member.path.clone()).collect();
    let plan = folder::plan(&paths, &folders);
    let mut budget = Budget::default();
    let mut files = Vec::new();
    for member in plan.read.iter().filter_map(|&index| held.get(index)) {
        // Only what came out counts: the size that the zip gives may be any.
        let bytes = member.unpack(zip, start, folder::most_of_a_file())?;
        if budget.take(bytes.len() as u64).is_none() {
            break;
        }
        files.push(File { path: member.path.clone(), bytes });
    }
    let config = plan.config.and_then(|index| held.get(index)).and_then(|member| match member.unpack(zip, start, MAX_CONFIG + 1) {
        Ok(bytes) => {
            let why = folder::config_too_large(member.size.max(bytes.len() as u64));
            if why.is_none() {
                files.push(File { path: member.path.clone(), bytes });
            }
            why
        }
        Err(why) => Some(says!("`{path}` could not be read ({why}): its settings are left out", path = &member.path, why)),
    });
    Ok((Folder { name, files, folders: plan.folders }, folder::together([budget.notice(), config])))
}

/// What the zip holds, where its central directory starts, and whether the zip says that its root is the project: with
/// the comment of `Download`, or with an entry for the root itself (`./`). Or why the page refuses the zip.
fn directory(zip: &[u8]) -> Result<(Vec<Member>, u64, bool), Said> {
    let damaged = || says!("it is not a zip, or it is damaged");
    let zip64 = || says!("it is a zip64, which the web page does not read");
    let end = end_record(zip).ok_or_else(damaged)?;
    let field = |at: u64, length: u64| number(zip, end + at, length).ok_or_else(damaged);
    if end.checked_sub(LOCATOR.1).and_then(|at| number(zip, at, 4)) == Some(LOCATOR.0) {
        return Err(zip64());
    }
    let (count, size, start) = (field(10, 2)?, field(12, 4)?, field(16, 4)?);
    if size == IN_ZIP64 || start == IN_ZIP64 {
        return Err(zip64());
    }
    if count == IN_ZIP64_SHORT {
        return Err(says!("it holds more than {most} files and folders", most = MAX_ENTRIES));
    }
    // One disk, and nothing between the directory and its end record.
    if field(4, 4)? != 0 || field(8, 2)? != count || start + size != end {
        return Err(damaged());
    }
    let mut is_project = usize::try_from(end + END.1).is_ok_and(|from| zip.get(from..) == Some(COMMENT));
    let mut members = Vec::new();
    let mut at = start;
    let mut data = 0u64;
    for _ in 0..count {
        let field = |from: u64, length: u64| number(zip, at + from, length).ok_or_else(damaged);
        if field(0, 4)? != CENTRAL.0 {
            return Err(damaged());
        }
        let (flags, method, crc) = (field(8, 2)?, field(10, 2)?, field(16, 4)?);
        let (compressed, size, offset) = (field(20, 4)?, field(24, 4)?, field(42, 4)?);
        let length = field(28, 2)?;
        let name = part(zip, at + CENTRAL.1, length).ok_or_else(damaged)?;
        at += CENTRAL.1 + length + field(30, 2)? + field(32, 2)?;
        if [compressed, size, offset].contains(&IN_ZIP64) {
            return Err(zip64());
        }
        // Two entries that share their bytes would be unpacked twice: a small zip could then take any time.
        data += LOCAL.1 + length + compressed;
        if data > start {
            return Err(damaged());
        }
        // Windows PowerShell 5.1 writes `\`.
        let whole = text_of(name, flags).replace('\\', "/");
        let shown = cut_text(&whole);
        if flags & ENCRYPTED != 0 {
            return Err(says!("`{path}` is encrypted", path = shown));
        }
        if ![STORED, DEFLATED].map(u64::from).contains(&method) {
            return Err(says!("`{path}` is compressed in a way that the web page does not read: only stored and deflated files open", path = shown));
        }
        let (path, is_folder) = whole.strip_suffix('/').map_or((whole.as_str(), false), |path| (path, true));
        let parts: Vec<&str> = path.split('/').filter(|part| *part != ".").collect();
        if parts.is_empty() && is_folder {
            is_project = true;
            continue;
        }
        let path = parts.join("/");
        if !stays(&path) {
            return Err(says!("the path `{path}` is not one inside a folder, with `/`", path = shown));
        }
        if path.split('/').next() != Some(OF_MACOS) {
            members.push(Member { path, name: name.to_vec(), is_folder, method, crc, compressed, size, offset });
        }
    }
    if at != end {
        return Err(damaged());
    }
    match twice(&mut members) {
        Some(path) => Err(says!("it holds `{path}` twice", path = cut_text(&path))),
        None => Ok((members, start, is_project)),
    }
}

/// Where the end record is: the last one whose comment ends with the zip.
fn end_record(zip: &[u8]) -> Option<u64> {
    let length = zip.len() as u64;
    let last = length.checked_sub(END.1)?;
    (last.saturating_sub(0xFFFF)..=last)
        .rev()
        .find(|&at| number(zip, at, 4) == Some(END.0) && number(zip, at + 20, 2).is_some_and(|comment| at + END.1 + comment == length))
}

/// Puts the entries in the order of their paths, and gives the path of a file that is there twice, or that is a folder
/// too.
fn twice(members: &mut [Member]) -> Option<String> {
    // By the names between the `/`, so that what a folder holds comes right after it.
    members.sort_by(|one, other| one.path.split('/').cmp(other.path.split('/')));
    let clash = |one: &Member, other: &Member| match other.path.strip_prefix(&one.path) {
        Some("") => !(one.is_folder && other.is_folder),
        Some(rest) => !one.is_folder && rest.starts_with('/'),
        None => false,
    };
    members.windows(2).find_map(|pair| match pair {
        [one, other] if clash(one, other) => Some(one.path.clone()),
        _ => None,
    })
}

/// The one folder that every entry is in, when there is one: not a hidden one, which a walk of `engine` leaves out.
fn one_root(members: &[Member]) -> Option<String> {
    let root = |member: &Member| match member.path.split_once('/') {
        Some((root, _)) => Some(root.to_owned()),
        None => member.is_folder.then(|| member.path.clone()),
    };
    let first = root(members.first()?)?;
    (folder::enters(&first) && members.iter().all(|member| root(member).as_ref() == Some(&first))).then_some(first)
}

/// Whether a path stays in the folder that the zip is unpacked into: [`plain`], and on no drive of Windows.
fn stays(path: &str) -> bool {
    plain(path) && !path.contains('\0') && !matches!(path.as_bytes(), [letter, b':', ..] if letter.is_ascii_alphabetic())
}

/// The name of an entry. Bit 11 of the flags says UTF-8, which macOS writes without saying so; else code page 437.
fn text_of(name: &[u8], flags: u64) -> String {
    match std::str::from_utf8(name) {
        Ok(name) => name.to_owned(),
        Err(_) if flags & u64::from(UTF8) != 0 => String::from_utf8_lossy(name).into_owned(),
        Err(_) => {
            let letter = |byte: &u8| match byte.checked_sub(0x80) {
                Some(high) => CP437.get(usize::from(high)).copied().unwrap_or(char::REPLACEMENT_CHARACTER),
                None => char::from(*byte),
            };
            name.iter().map(letter).collect()
        }
    }
}

impl Member {
    /// The first `most` bytes of the file, in a zip whose central directory is at `start`. A file that ends before them
    /// is as long as the zip says, with its checksum.
    fn unpack(&self, zip: &[u8], start: u64, most: u64) -> Result<Vec<u8>, Said> {
        let damaged = || says!("`{path}` is damaged", path = cut_text(&self.path));
        let data = self.data(zip, start).ok_or_else(damaged)?;
        let mut bytes = Vec::new();
        let read = if self.method == u64::from(STORED) {
            data.take(most).read_to_end(&mut bytes)
        } else {
            DeflateDecoder::new(data).take(most).read_to_end(&mut bytes)
        };
        let length = read.map_err(|_| damaged())? as u64;
        if length < most && (length != self.size || u64::from(crc32fast::hash(&bytes)) != self.crc) {
            return Err(damaged());
        }
        Ok(bytes)
    }

    /// Its bytes in the zip, after the local header that the directory points to, which must name the same file.
    fn data<'zip>(&self, zip: &'zip [u8], start: u64) -> Option<&'zip [u8]> {
        let field = |at: u64, length: u64| number(zip, self.offset + at, length);
        let length = field(26, 2)?;
        let from = self.offset + LOCAL.1 + length + field(28, 2)?;
        let sound = field(0, 4)? == LOCAL.0 && part(zip, self.offset + LOCAL.1, length)? == self.name && from + self.compressed <= start;
        part(zip, from, self.compressed).filter(|_| sound)
    }
}

/// A part of the zip, if it is all there. The offsets are `u64`, which no sum of the fields passes.
fn part(zip: &[u8], at: u64, length: u64) -> Option<&[u8]> {
    zip.get(usize::try_from(at).ok()?..usize::try_from(at + length).ok()?)
}

/// A field of the format, its lowest byte first.
fn number(zip: &[u8], at: u64, length: u64) -> Option<u64> {
    Some(part(zip, at, length)?.iter().rev().fold(0, |value, byte| (value << 8) | u64::from(*byte)))
}

/// A zip that holds one empty file, `a.lcf`, whose data is `groups` times four deflate blocks that give no byte: the
/// larger it is, the longer it takes to unpack, with nothing to count. For the tests, and the smoke test of the page.
pub fn endless(groups: usize) -> Vec<u8> {
    let name = b"a.lcf";
    // Fixed Huffman blocks of ten bits, `010` then `0000000`, and the last one.
    let data = [[0x02, 0x08, 0x20, 0x80, 0].repeat(groups), vec![0x03, 0]].concat();
    let small = |length: usize| u32::try_from(length).unwrap_or(u32::MAX).to_le_bytes();
    // What both headers hold: version 2.0, no flags, deflated, no time, no checksum, the sizes, the length of the name.
    let fields = [&[20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0][..], &small(data.len()), &[0; 4], &[5, 0, 0, 0]].concat();
    let local = [&b"PK\x03\x04"[..], &fields, name, &data].concat();
    let central = [&b"PK\x01\x02\x14\0"[..], &fields, &[0; 14], name].concat();
    let end = [&b"PK\x05\x06\0\0\0\0\x01\0\x01\0"[..], &small(central.len()), &small(local.len()), &[0; 2]].concat();
    [local, central, end].concat()
}

#[cfg(test)]
mod tests {
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    use super::*;
    use crate::archive::{self, Entry, Stamp};
    use crate::folder::CONFIG;

    fn file(path: &str, bytes: &[u8]) -> Entry {
        Entry::File { path: path.to_owned(), bytes: bytes.to_vec() }
    }

    /// As `Download` writes it.
    fn saved(entries: &[Entry]) -> Vec<u8> {
        archive::write(entries, Stamp::default()).unwrap()
    }

    /// As another program writes it: with no comment.
    fn zip(entries: &[Entry]) -> Vec<u8> {
        let mut zip = saved(entries);
        zip.truncate(zip.len() - COMMENT.len());
        let length = zip.len() - 2;
        zip[length..].copy_from_slice(&[0, 0]);
        zip
    }

    /// The zip with each `from` in it made `to`, of the same length: in a local header and in the central directory.
    fn patched(mut zip: Vec<u8>, from: &[u8], to: &[u8]) -> Vec<u8> {
        assert_eq!(from.len(), to.len());
        let found: Vec<usize> = zip.windows(from.len()).enumerate().filter(|(_, bytes)| *bytes == from).map(|(at, _)| at).collect();
        assert!(!found.is_empty(), "{from:?} is not in the zip");
        for at in found {
            zip[at..at + to.len()].copy_from_slice(to);
        }
        zip
    }

    /// The zip with the bytes at `at` of each record of this signature made `to`.
    fn in_record(mut zip: Vec<u8>, signature: u64, at: usize, to: &[u8]) -> Vec<u8> {
        let signature = u32::try_from(signature).unwrap().to_le_bytes();
        let found: Vec<usize> = zip.windows(4).enumerate().filter(|(_, bytes)| *bytes == signature).map(|(at, _)| at).collect();
        assert!(!found.is_empty());
        for record in found {
            zip[record + at..record + at + to.len()].copy_from_slice(to);
        }
        zip
    }

    fn refused(zip: &[u8]) -> String {
        open("p.zip", zip).expect_err("it opened").english()
    }

    fn paths(folder: &Folder) -> Vec<&str> {
        folder.files.iter().map(|file| file.path.as_str()).collect()
    }

    /// What `Download` writes opens as it was: the program files, the manifest, the settings and the empty folders.
    #[test]
    fn a_zip_of_download_opens_as_the_folder_it_was_saved_from() {
        let text = "labcraft 1\n\nfn main() -> () {}\n".repeat(40);
        let whole = saved(&[
            file(".labcraft/config.toml", b"[editor]\ndrag_pans = true\n"),
            Entry::Folder("empty".to_owned()),
            file("main.lcf", text.as_bytes()),
            file("meas/labcraft.toml", b"name = \"meas\"\n"),
            file("meas/ünï.lcf", b"x"),
            file("notes.txt", b"not read"),
        ]);
        let (folder, notice) = open("bench.zip", &whole).unwrap();
        assert_eq!((folder.name.as_str(), notice), ("bench", None));
        assert_eq!(paths(&folder), ["main.lcf", "meas/ünï.lcf", "meas/labcraft.toml", CONFIG]);
        assert_eq!(folder.files[0].bytes, text.as_bytes(), "deflated");
        assert_eq!(folder.files[1].bytes, b"x", "stored");
        assert_eq!(folder.folders, ["empty"]);
    }

    /// A project whose root holds one folder and no file opens with that folder, and a zip with an entry for its root too.
    #[test]
    fn a_zip_that_says_its_root_keeps_its_one_folder() {
        let meas = [file("meas/labcraft.toml", b"name = \"meas\"\n"), file("meas/volt.lcf", b"x")];
        let (folder, _) = open("bench.zip", &saved(&meas)).unwrap();
        assert_eq!((folder.name.as_str(), paths(&folder)), ("bench", vec!["meas/volt.lcf", "meas/labcraft.toml"]));
        let (folder, _) = open("bench.zip", &saved(&[Entry::Folder("empty".to_owned())])).unwrap();
        assert_eq!((folder.name.as_str(), folder.folders), ("bench", vec!["empty".to_owned()]));
        // `tar -a -c -f bench.zip .` of Windows.
        let of_tar = patched(zip(&[&[Entry::Folder("@".to_owned())][..], &meas[..]].concat()), b"@/", b"./");
        let (folder, _) = open("bench.zip", &of_tar).unwrap();
        assert_eq!((folder.name.as_str(), paths(&folder)), ("bench", vec!["meas/volt.lcf", "meas/labcraft.toml"]));
        assert!(folder.folders.is_empty());
    }

    /// `\` separates as `/` does (`Compress-Archive` of Windows PowerShell 5.1), and a part `.` is left out.
    #[test]
    fn the_paths_that_windows_writes_are_read() {
        let whole = zip(&[Entry::Folder("bench/empty".to_owned()), file("bench/main.lcf", b"x")]);
        let of_powershell = patched(patched(whole, b"bench/main.lcf", b"bench\\main.lcf"), b"bench/empty/", b"bench\\empty\\");
        let (folder, _) = open("p.zip", &of_powershell).unwrap();
        assert_eq!((folder.name.as_str(), paths(&folder), folder.folders.clone()), ("bench", vec!["main.lcf"], vec!["empty".to_owned()]));
        for path in ["././a.lcf", ".\\.\\a.lcf"] {
            let (folder, _) = open("p.zip", &patched(zip(&[file("1/2/a.lcf", b"x")]), b"1/2/a.lcf", path.as_bytes())).unwrap();
            assert_eq!((folder.name.as_str(), paths(&folder)), ("p", vec!["a.lcf"]), "{path:?}");
        }
        let both = patched(zip(&[file("a/b.lcf", b"1"), file("a!b.lcf", b"2")]), b"a!b.lcf", b"a\\b.lcf");
        assert!(refused(&both).contains("`a/b.lcf` twice"));
    }

    /// One entry of blocks that give no byte: an empty file, which takes as long as the zip is large.
    #[test]
    fn blocks_that_give_nothing_unpack_to_nothing() {
        let (folder, _) = open("p.zip", &endless(1000)).unwrap();
        assert_eq!((paths(&folder), folder.files[0].bytes.len()), (vec!["a.lcf"], 0));
    }

    /// A refusal shows the start of a long path.
    #[test]
    fn a_long_path_is_cut_in_a_refusal() {
        let long = zip(&[file(&format!("@@/{}", "x".repeat(60_000)), b"x")]);
        assert!(refused(&patched(long, b"@@/", b"../")).len() < 1000);
    }

    /// One folder that holds everything is the project, and gives it its name; what macOS adds beside it does not count.
    #[test]
    fn a_zip_of_one_folder_opens_that_folder() {
        let one = [Entry::Folder("bench".to_owned()), file("bench/a.lcf", b"a"), file("bench/sub/b.lcf", b"b")];
        let (folder, _) = open("p.zip", &zip(&one)).unwrap();
        assert_eq!((folder.name.as_str(), paths(&folder)), ("bench", vec!["a.lcf", "sub/b.lcf"]));
        let of_a_mac = [&one[..], &[file("__MACOSX/bench/._a.lcf", b"attributes")]].concat();
        assert_eq!(open("p.zip", &zip(&of_a_mac)).unwrap().0, folder);
        // Two folders, a file beside the folder, or one hidden folder: the zip is the project.
        for beside in [file("other/c.lcf", b"c"), file("c.lcf", b"c")] {
            let (folder, _) = open("p.zip", &zip(&[&one[..], &[beside]].concat())).unwrap();
            assert_eq!((folder.name.as_str(), folder.files.len()), ("p", 3));
            assert_eq!(folder.files.iter().filter(|file| file.path.starts_with("bench/")).count(), 2);
        }
        let (folder, _) = open("p.zip", &zip(&[file(CONFIG, b"")])).unwrap();
        assert_eq!((folder.name.as_str(), paths(&folder)), ("p", vec![CONFIG]));
        let (folder, _) = open("p.zip", &zip(&[file("main.lcf", b"")])).unwrap();
        assert_eq!((folder.name.as_str(), paths(&folder)), ("p", vec!["main.lcf"]));
    }

    #[test]
    fn a_path_that_leaves_the_folder_is_refused() {
        let whole = zip(&[file("aa/bb.lcf", b"x")]);
        for path in
            ["../bb.lcf", "/a/bb.lcf", "C:/bb.lcf", "a//bb.lcf", "a/../.lcf", "aa/bb.lc\0", "..\\bb.lcf", "\\a\\bb.lcf", "C:\\bb.lcf", "a\\..\\.lcf"]
        {
            assert!(refused(&patched(whole.clone(), b"aa/bb.lcf", path.as_bytes())).contains("is not one inside a folder"), "{path:?}");
        }
    }

    #[test]
    fn a_path_twice_is_refused() {
        let same = zip(&[file("a.lcf", b"1"), file("b.lcf", b"2")]);
        assert!(refused(&patched(same, b"b.lcf", b"a.lcf")).contains("`a.lcf` twice"));
        // A file that is a folder too, with a name between them in the order of their letters.
        let both = zip(&[file("a", b"1"), file("a!b", b"2"), file("a/b", b"3")]);
        assert!(refused(&both).contains("`a` twice"));
        let folders = zip(&[Entry::Folder("a".to_owned()), Entry::Folder("b".to_owned()), file("a/b.lcf", b"3")]);
        assert!(open("p.zip", &patched(folders, b"b/", b"a/")).is_ok(), "a folder listed twice is one folder");
    }

    #[test]
    fn what_the_page_does_not_read_is_refused() {
        let whole = zip(&[file("a.lcf", b"x"), file("b.txt", b"y")]);
        assert!(refused(&in_record(whole.clone(), CENTRAL.0, 8, &[1, 8])).contains("`a.lcf` is encrypted"));
        assert!(refused(&in_record(whole.clone(), CENTRAL.0, 10, &[12, 0])).contains("`a.lcf` is compressed in a way"));
        for at in [20, 24, 42] {
            assert!(refused(&in_record(whole.clone(), CENTRAL.0, at, &[0xFF; 4])).contains("zip64"), "{at}");
        }
        for at in [12, 16] {
            assert!(refused(&in_record(whole.clone(), END.0, at, &[0xFF; 4])).contains("zip64"), "{at}");
        }
        let end = whole.len() - 22;
        let mut located = whole.clone();
        located.splice(end..end, [&[0x50, 0x4b, 0x06, 0x07][..], &[0; 16]].concat());
        assert!(refused(&located).contains("zip64"));
        let many = in_record(in_record(whole, END.0, 8, &[0xFF; 2]), END.0, 10, &[0xFF; 2]);
        assert!(refused(&many).contains("more than 65534 files and folders"));
    }

    #[test]
    fn a_zip_that_is_not_sound_is_refused() {
        let whole = zip(&[file("a.lcf", b"x"), file("b.lcf", b"y")]);
        assert!(open("p.zip", &whole).is_ok());
        let damaged = |zip: &[u8]| refused(zip).contains("not a zip, or it is damaged");
        assert!(damaged(b"") && damaged(b"labcraft 1\n"));
        for length in 0..whole.len() {
            assert!(open("p.zip", &whole[..length]).is_err(), "cut at {length}");
        }
        // One entry less than the directory has, one more, another disk, a directory that starts elsewhere.
        for (at, to) in [(8, [1, 0, 1, 0]), (8, [3, 0, 3, 0]), (4, [1, 0, 0, 0]), (4, [0, 0, 1, 0]), (16, [1, 0, 0, 0])] {
            assert!(damaged(&in_record(whole.clone(), END.0, at, &to)), "{at}: {to:?}");
        }
        // Two entries of one set of bytes: each alone fits, both do not.
        let large = zip(&[file("a.lcf", &[b'x'; 200]), file("b.lcf", b"y")]);
        let first = large.windows(4).position(|bytes| bytes == [0x50, 0x4b, 0x01, 0x02]).unwrap();
        let second = first + 46 + 5;
        let mut shared = large.clone();
        shared.copy_within(first + 10..first + 28, second + 10);
        shared.copy_within(first + 42..first + 46, second + 42);
        let same_size = zip(&[file("a.lcf", &[b'x'; 200]), file("b.lcf", &[b'x'; 200])]);
        assert!(open("p.zip", &same_size).is_ok());
        assert!(damaged(&shared));
    }

    /// The bytes of a file are those the zip promised, or the zip does not open.
    #[test]
    fn a_damaged_file_is_refused() {
        let text = b"labcraft 1\n".repeat(50);
        for entries in [[file("a.lcf", b"xyz")], [file("a.lcf", &text)]] {
            let whole = zip(&entries);
            let damaged = |zip: &[u8]| refused(zip).contains("`a.lcf` is damaged");
            assert!(damaged(&in_record(whole.clone(), CENTRAL.0, 16, &[0; 4])), "its checksum");
            assert!(damaged(&in_record(whole.clone(), CENTRAL.0, 24, &[2, 0, 0, 0])), "a size smaller than what comes out");
            assert!(damaged(&in_record(whole.clone(), LOCAL.0, 30, b"b")), "a local header that names another file");
            assert!(damaged(&in_record(whole.clone(), CENTRAL.0, 42, &[1, 0, 0, 0])), "no local header there");
            let mut broken = whole;
            broken[35] ^= 0xFF;
            assert!(damaged(&broken), "its bytes");
        }
        // A file that the page leaves out is not unpacked.
        let beside = in_record(zip(&[file("a.txt", b"xyz")]), CENTRAL.0, 16, &[0; 4]);
        assert!(open("p.zip", &beside).is_ok());
    }

    /// A file larger than `check` reads gives one byte past that limit, whatever size the zip says, and the files stop at
    /// [`MAX_READ`] in all.
    #[test]
    fn what_comes_out_is_bounded_whatever_the_zip_says() {
        let most = folder::most_of_a_file();
        let large = vec![b' '; usize::try_from(most).unwrap() + 10];
        let whole = zip(&[file("a.lcf", &large)]);
        assert!(whole.len() < large.len() / 100, "a small zip");
        for said in [None, Some([1, 0, 0, 0])] {
            let zip = said.map_or_else(|| whole.clone(), |size| in_record(whole.clone(), CENTRAL.0, 24, &size));
            let (folder, notice) = open("p.zip", &zip).unwrap();
            assert_eq!((folder.files[0].bytes.len() as u64, notice), (most, None));
        }
        let count = usize::try_from(MAX_READ / most).unwrap() + 2;
        let many: Vec<Entry> = (0..count).map(|at| file(&format!("f{at:04}.lcf"), &large)).collect();
        let (folder, notice) = open("p.zip", &zip(&many)).unwrap();
        assert_eq!(folder.files.len() as u64, MAX_READ / most);
        assert!(notice.unwrap().english().contains("64 MiB"));
    }

    /// Settings that are too large or do not read are left out, and said; the project opens.
    #[test]
    fn settings_that_do_not_read_are_left_out() {
        let large = vec![b'#'; usize::try_from(MAX_CONFIG).unwrap() + 1];
        let damaged = patched(zip(&[file(CONFIG, b"settings"), file("a.lcf", b"x")]), b"settings", b"Settings");
        for (zip, why) in [(zip(&[file(CONFIG, &large), file("a.lcf", b"x")]), "1 MiB"), (damaged, "is damaged")] {
            let (folder, notice) = open("p.zip", &zip).unwrap();
            assert_eq!(paths(&folder), ["a.lcf"]);
            assert!(notice.unwrap().english().contains(why), "{why}");
        }
        assert_eq!(too_large("p.zip", MAX_ZIP), None);
        assert!(too_large("p.zip", MAX_ZIP + 1).unwrap().english().contains("128 MiB"));
    }

    /// A name that does not say UTF-8 is UTF-8 when it reads as such, else of code page 437.
    #[test]
    fn a_name_is_read_in_its_encoding() {
        assert_eq!(text_of("é.lcf".as_bytes(), 0), "é.lcf");
        assert_eq!(text_of(b"\x82\xff.lcf", 0), "é\u{a0}.lcf");
        assert_eq!(text_of(b"\x82.lcf", u64::from(UTF8)), "\u{fffd}.lcf");
    }

    /// A zip of another writer, the `zip` crate, with a comment.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_zip_of_another_writer_opens() {
        use std::io::Write as _;
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        writer.set_comment("made by hand").unwrap();
        let text = b"labcraft 1\n".repeat(50);
        writer.add_directory("bench/empty/", zip::write::SimpleFileOptions::default()).unwrap();
        for (path, method) in [("bench/a.lcf", zip::CompressionMethod::Deflated), ("bench/b.lcf", zip::CompressionMethod::Stored)] {
            writer.start_file(path, zip::write::SimpleFileOptions::default().compression_method(method)).unwrap();
            writer.write_all(&text).unwrap();
        }
        let (folder, _) = open("p.zip", &writer.finish().unwrap().into_inner()).unwrap();
        assert_eq!((folder.name.as_str(), paths(&folder)), ("bench", vec!["a.lcf", "b.lcf"]));
        assert!(folder.files.iter().all(|file| file.bytes == text));
        assert_eq!(folder.folders, ["empty"]);
    }
}
