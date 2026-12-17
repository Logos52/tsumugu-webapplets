//! Reads values out of a FlatBuffer, the format of a TFLite file.
//!
//! Every offset comes from the file, so every one is checked. A damaged file gives an error
//! and never a panic.

/// What went wrong, in words for the learner's error message.
pub type Res<T> = Result<T, &'static str>;

const DAMAGED: &str = "the model file is damaged";

/// `N` bytes at `at`.
fn bytes<const N: usize>(b: &[u8], at: usize) -> Res<[u8; N]> {
    part(b, at, N)?.try_into().map_err(|_| DAMAGED)
}

/// `len` bytes from `at` on.
pub fn part(b: &[u8], at: usize, len: usize) -> Res<&[u8]> {
    at.checked_add(len).and_then(|end| b.get(at..end)).ok_or(DAMAGED)
}

pub fn u16_at(b: &[u8], at: usize) -> Res<usize> {
    bytes(b, at).map(|v| usize::from(u16::from_le_bytes(v)))
}

pub fn u32_at(b: &[u8], at: usize) -> Res<usize> {
    usize::try_from(u32::from_le_bytes(bytes(b, at)?)).map_err(|_| DAMAGED)
}

/// The place an offset at `at` points to.
fn follow(b: &[u8], at: usize) -> Res<usize> {
    u32_at(b, at)?.checked_add(at).ok_or(DAMAGED)
}

/// A value that a table or a list can hold directly.
pub trait Value: Sized {
    const SIZE: usize;
    fn read(b: &[u8], at: usize) -> Res<Self>;
}

macro_rules! values {
    ($($t:ty)*) => { $(impl Value for $t {
        const SIZE: usize = size_of::<$t>();
        fn read(b: &[u8], at: usize) -> Res<Self> {
            bytes(b, at).map(<$t>::from_le_bytes)
        }
    })* };
}
values!(u8 i8 i32 u32 i64 f32);

/// A record whose fields are found through a list of offsets. Any field can be absent.
#[derive(Clone, Copy)]
pub struct Table<'a> {
    b: &'a [u8],
    at: usize,
    /// Where the list of field offsets is, and how many bytes it has.
    fields: usize,
    size: usize,
}

impl<'a> Table<'a> {
    /// The outermost table of a file that carries the four letters `id`.
    pub fn root(b: &'a [u8], id: &[u8; 4]) -> Res<Table<'a>> {
        if part(b, 4, 4)? != id {
            return Err("this is not a model file");
        }
        Table::new(b, follow(b, 0)?)
    }

    fn new(b: &'a [u8], at: usize) -> Res<Table<'a>> {
        let back = i64::from(i32::read(b, at)?);
        let fields = i64::try_from(at).ok().and_then(|at| usize::try_from(at - back).ok()).ok_or(DAMAGED)?;
        Ok(Table { b, at, fields, size: u16_at(b, fields)? })
    }

    /// Where field `n` is, or `None` when it is absent.
    fn find(&self, n: usize) -> Res<Option<usize>> {
        let slot = 4 + 2 * n;
        if slot + 2 > self.size {
            return Ok(None);
        }
        match u16_at(self.b, self.fields + slot)? {
            0 => Ok(None),
            offset => self.at.checked_add(offset).map(Some).ok_or(DAMAGED),
        }
    }

    /// The number in field `n`, or `or` when the field is absent.
    pub fn get<T: Value>(&self, n: usize, or: T) -> Res<T> {
        self.find(n)?.map_or(Ok(or), |at| T::read(self.b, at))
    }

    /// The table in field `n`.
    pub fn table(&self, n: usize) -> Res<Option<Table<'a>>> {
        self.find(n)?.map(|at| Table::new(self.b, follow(self.b, at)?)).transpose()
    }

    /// The list of numbers in field `n`. An absent list is empty.
    pub fn list<T: Value>(&self, n: usize) -> Res<Vec<T>> {
        let (at, len) = self.span(n, T::SIZE)?;
        (0..len).map(|i| T::read(self.b, at + i * T::SIZE)).collect()
    }

    /// The list of tables in field `n`. An absent list is empty.
    pub fn tables(&self, n: usize) -> Res<Vec<Table<'a>>> {
        let (at, len) = self.span(n, 4)?;
        (0..len).map(|i| Table::new(self.b, follow(self.b, at + i * 4)?)).collect()
    }

    /// Where the bytes in field `n` start, and how many there are.
    pub fn blob(&self, n: usize) -> Res<(usize, usize)> {
        self.span(n, 1)
    }

    /// The text in field `n`.
    pub fn text(&self, n: usize) -> Res<&'a [u8]> {
        let (at, len) = self.span(n, 1)?;
        part(self.b, at, len)
    }

    /// Start and length of a list whose items take `size` bytes each. The whole list is in the file.
    fn span(&self, n: usize, size: usize) -> Res<(usize, usize)> {
        let Some(at) = self.find(n)? else { return Ok((0, 0)) };
        let at = follow(self.b, at)?;
        let len = u32_at(self.b, at)?;
        part(self.b, at + 4, len.checked_mul(size).ok_or(DAMAGED)?)?;
        Ok((at + 4, len))
    }
}
