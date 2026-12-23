//! Talks to the OneNote desktop app. Reads only.
use std::ffi::c_void;
use windows::{
    core::*,
    Win32::System::Com::*,
};

type Text = *const c_void; // a borrowed BSTR

// OneNote's generic scripting interface is broken on many Office installs ("Library not registered"),
// so this uses the typed one. The order of the methods is the contract: it was read from Microsoft's
// own Microsoft.Office.Interop.OneNote.dll. The skipped ones include deleting pages: never call them.
#[interface("452ac71a-b655-4967-a208-a4cc39dd7949")]
unsafe trait IOneNote: IUnknown {
    fn _dispatch0(&self) -> HRESULT;
    fn _dispatch1(&self) -> HRESULT;
    fn _dispatch2(&self) -> HRESULT;
    fn _dispatch3(&self) -> HRESULT;
    fn get_hierarchy(&self, start: Text, scope: i32, xml: *mut BSTR, schema: i32) -> HRESULT;
    fn _update_hierarchy(&self) -> HRESULT;
    fn _open_hierarchy(&self) -> HRESULT;
    fn _delete_hierarchy(&self) -> HRESULT;
    fn _create_new_page(&self) -> HRESULT;
    fn _close_notebook(&self) -> HRESULT;
    fn _get_hierarchy_parent(&self) -> HRESULT;
    fn get_page_content(&self, page: Text, xml: *mut BSTR, info: i32, schema: i32) -> HRESULT;
}

const PAGES: i32 = 4;
const BASIC: i32 = 0;
const XML_2013: i32 = 2;

pub struct OneNote(IOneNote);

impl OneNote {
    /// Would start OneNote if it were closed, so check that it runs first.
    pub fn connect() -> Result<Self> {
        unsafe {
            let id = CLSIDFromProgID(w!("OneNote.Application"))?;
            let app: IUnknown = CoCreateInstance(&id, None, CLSCTX_LOCAL_SERVER)?;
            Ok(OneNote(app.cast()?))
        }
    }
    pub fn hierarchy(&self) -> Result<String> {
        let (all, mut xml) = (BSTR::new(), BSTR::new());
        unsafe { self.0.get_hierarchy(borrow(&all), PAGES, &mut xml, XML_2013).ok()? };
        Ok(xml.to_string())
    }
    pub fn page(&self, id: &str) -> Result<String> {
        let (id, mut xml) = (BSTR::from(id), BSTR::new());
        unsafe { self.0.get_page_content(borrow(&id), &mut xml, BASIC, XML_2013).ok()? };
        Ok(xml.to_string())
    }
}

fn borrow(s: &BSTR) -> Text {
    // A BSTR is exactly one pointer; the callee only looks at it.
    unsafe { std::mem::transmute_copy(s) }
}
