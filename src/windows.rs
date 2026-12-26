//! Windows SDK bindings. The UI, COM interfaces and file I/O use the x64 ABI.
use crate::*;
pub(crate) type HBITMAP__ = c_void;
pub(crate) type HBRUSH__ = c_void;
pub(crate) type HDC__ = c_void;
pub(crate) type HDROP__ = c_void;
pub(crate) type HENHMETAFILE__ = c_void;
pub(crate) type HFONT__ = c_void;
pub(crate) type HICON__ = c_void;
pub(crate) type HINSTANCE__ = c_void;
pub(crate) type HKEY__ = c_void;
pub(crate) type HMENU__ = c_void;
pub(crate) type HPEN__ = c_void;
pub(crate) type HRGN__ = c_void;
pub(crate) type HSTRING__ = c_void;
pub(crate) type HWND__ = c_void;
pub(crate) type IAdviseSink = c_void;
pub(crate) type IBindCtx = c_void;
pub(crate) type IContextMenu = c_void;
pub(crate) type IEnumFORMATETC = c_void;
pub(crate) type IEnumSTATDATA = c_void;
pub(crate) type IEnumShellItems = c_void;
pub(crate) type IFileDialogEvents = c_void;
pub(crate) type IShellExtInit = c_void;
pub(crate) type IShellItemFilter = c_void;
pub(crate) type IStorage = c_void;
pub(crate) type IStream = c_void;
pub(crate) type IUnknown = c_void;
pub(crate) type WINTRUST_BLOB_INFO_ = c_void;
pub(crate) type WINTRUST_CATALOG_INFO_ = c_void;
pub(crate) type WINTRUST_CERT_INFO_ = c_void;
pub(crate) type WINTRUST_DETACHED_SIG_INFO_ = c_void;
pub(crate) type WINTRUST_SGNR_INFO_ = c_void;
pub(crate) type WINTRUST_SIGNATURE_SETTINGS_ = c_void;
pub(crate) type _CERT_CHAIN_CONTEXT = c_void;
pub(crate) type _CERT_CHAIN_ELEMENT = c_void;
pub(crate) type _CERT_EXTENSION = c_void;
pub(crate) type _CMSG_SIGNER_INFO = c_void;
pub(crate) type _COMDLG_FILTERSPEC = c_void;
pub(crate) type _CRYPT_PROVIDER_DATA = c_void;
pub(crate) type _CTL_CONTEXT = c_void;
pub(crate) type _ITEMIDLIST = c_void;
pub(crate) type _RTL_CRITICAL_SECTION_DEBUG = c_void;
pub(crate) type _SECURITY_ATTRIBUTES = c_void;
pub(crate) type __FIAsyncOperationProgressHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress =
    c_void;
pub(crate) type __FIAsyncOperation_1___FIVectorView_1_Windows__CApplicationModel__CCore__CAppListEntry =
    c_void;
pub(crate) type __FIIterable_1_HSTRING = c_void;
pub(crate) type __FIIterable_1_Windows__CFoundation__CUri = c_void;
pub(crate) type __FIIterable_1_Windows__CManagement__CDeployment__CPackageUserInformation = c_void;
pub(crate) type __FIVectorView_1_Windows__CApplicationModel__CCore__CAppListEntry = c_void;
pub(crate) type __FIVectorView_1_Windows__CApplicationModel__CPackage = c_void;
pub(crate) type __FIVector_1_HSTRING = c_void;
pub(crate) type __FIVector_1_Windows__CApplicationModel__CPackage = c_void;
pub(crate) type __FIVector_1_Windows__CFoundation__CUri = c_void;
pub(crate) type __x_ABI_CWindows_CApplicationModel_CPackageVersion = c_void;
pub(crate) type __x_ABI_CWindows_CFoundation_CDateTime = c_void;
pub(crate) type __x_ABI_CWindows_CFoundation_CIWwwFormUrlDecoderRuntimeClass = c_void;
pub(crate) type __x_ABI_CWindows_CFoundation_CSize = c_void;
pub(crate) type __x_ABI_CWindows_CManagement_CDeployment_CIAddPackageOptions = c_void;
pub(crate) type __x_ABI_CWindows_CManagement_CDeployment_CIPackageVolume = c_void;
pub(crate) type __x_ABI_CWindows_CManagement_CDeployment_CIStagePackageOptions = c_void;
pub(crate) type __x_ABI_CWindows_CStorage_CIStorageFolder = c_void;
pub(crate) type __x_ABI_CWindows_CStorage_CStreams_CIRandomAccessStreamReference = c_void;
pub(crate) type _tagpropertykey = c_void;
pub(crate) type tagDVTARGETDEVICE = c_void;
pub(crate) type tagTPMPARAMS = c_void;
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IAsyncInfo {
    pub(crate) lpVtbl: *mut IAsyncInfoVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IAsyncInfoVtbl {
    pub(crate) QueryInterface:
        Option<unsafe extern "C" fn(*mut IAsyncInfo, *mut _GUID, *mut *mut c_void) -> i32>,
    pub(crate) AddRef: Option<unsafe extern "C" fn(*mut IAsyncInfo) -> u32>,
    pub(crate) Release: Option<unsafe extern "C" fn(*mut IAsyncInfo) -> u32>,
    pub(crate) GetIids:
        Option<unsafe extern "C" fn(*mut IAsyncInfo, *mut u32, *mut *mut _GUID) -> i32>,
    pub(crate) GetRuntimeClassName:
        Option<unsafe extern "C" fn(*mut IAsyncInfo, *mut *mut HSTRING__) -> i32>,
    pub(crate) GetTrustLevel: Option<unsafe extern "C" fn(*mut IAsyncInfo, *mut i32) -> i32>,
    pub(crate) get_Id: Option<unsafe extern "C" fn(*mut IAsyncInfo, *mut u32) -> i32>,
    pub(crate) get_Status: Option<unsafe extern "C" fn(*mut IAsyncInfo, *mut i32) -> i32>,
    pub(crate) get_ErrorCode: Option<unsafe extern "C" fn(*mut IAsyncInfo, *mut i32) -> i32>,
    pub(crate) Cancel: Option<unsafe extern "C" fn(*mut IAsyncInfo) -> i32>,
    pub(crate) Close: Option<unsafe extern "C" fn(*mut IAsyncInfo) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IClassFactory {
    pub(crate) lpVtbl: *mut IClassFactoryVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IClassFactoryVtbl {
    pub(crate) QueryInterface:
        Option<unsafe extern "C" fn(*mut IClassFactory, *mut _GUID, *mut *mut c_void) -> i32>,
    pub(crate) AddRef: Option<unsafe extern "C" fn(*mut IClassFactory) -> u32>,
    pub(crate) Release: Option<unsafe extern "C" fn(*mut IClassFactory) -> u32>,
    pub(crate) CreateInstance: Option<
        unsafe extern "C" fn(
            *mut IClassFactory,
            *mut IUnknown,
            *mut _GUID,
            *mut *mut c_void,
        ) -> i32,
    >,
    pub(crate) LockServer: Option<unsafe extern "C" fn(*mut IClassFactory, i32) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IContextMenuVtbl {
    pub(crate) QueryInterface:
        Option<unsafe extern "C" fn(*mut IContextMenu, *mut _GUID, *mut *mut c_void) -> i32>,
    pub(crate) AddRef: Option<unsafe extern "C" fn(*mut IContextMenu) -> u32>,
    pub(crate) Release: Option<unsafe extern "C" fn(*mut IContextMenu) -> u32>,
    pub(crate) QueryContextMenu:
        Option<unsafe extern "C" fn(*mut IContextMenu, *mut HMENU__, u32, u32, u32, u32) -> i32>,
    pub(crate) InvokeCommand:
        Option<unsafe extern "C" fn(*mut IContextMenu, *mut _CMINVOKECOMMANDINFO) -> i32>,
    pub(crate) GetCommandString:
        Option<unsafe extern "C" fn(*mut IContextMenu, usize, u32, *mut u32, *mut i8, u32) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IDataObject {
    pub(crate) lpVtbl: *mut IDataObjectVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IDataObjectVtbl {
    pub(crate) QueryInterface:
        Option<unsafe extern "C" fn(*mut IDataObject, *mut _GUID, *mut *mut c_void) -> i32>,
    pub(crate) AddRef: Option<unsafe extern "C" fn(*mut IDataObject) -> u32>,
    pub(crate) Release: Option<unsafe extern "C" fn(*mut IDataObject) -> u32>,
    pub(crate) GetData:
        Option<unsafe extern "C" fn(*mut IDataObject, *mut tagFORMATETC, *mut tagSTGMEDIUM) -> i32>,
    pub(crate) GetDataHere:
        Option<unsafe extern "C" fn(*mut IDataObject, *mut tagFORMATETC, *mut tagSTGMEDIUM) -> i32>,
    pub(crate) QueryGetData:
        Option<unsafe extern "C" fn(*mut IDataObject, *mut tagFORMATETC) -> i32>,
    pub(crate) GetCanonicalFormatEtc:
        Option<unsafe extern "C" fn(*mut IDataObject, *mut tagFORMATETC, *mut tagFORMATETC) -> i32>,
    pub(crate) SetData: Option<
        unsafe extern "C" fn(*mut IDataObject, *mut tagFORMATETC, *mut tagSTGMEDIUM, i32) -> i32,
    >,
    pub(crate) EnumFormatEtc:
        Option<unsafe extern "C" fn(*mut IDataObject, u32, *mut *mut IEnumFORMATETC) -> i32>,
    pub(crate) DAdvise: Option<
        unsafe extern "C" fn(
            *mut IDataObject,
            *mut tagFORMATETC,
            u32,
            *mut IAdviseSink,
            *mut u32,
        ) -> i32,
    >,
    pub(crate) DUnadvise: Option<unsafe extern "C" fn(*mut IDataObject, u32) -> i32>,
    pub(crate) EnumDAdvise:
        Option<unsafe extern "C" fn(*mut IDataObject, *mut *mut IEnumSTATDATA) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IEnumExplorerCommand {
    pub(crate) lpVtbl: *mut IEnumExplorerCommandVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IEnumExplorerCommandVtbl {
    pub(crate) QueryInterface: Option<
        unsafe extern "C" fn(*mut IEnumExplorerCommand, *mut _GUID, *mut *mut c_void) -> i32,
    >,
    pub(crate) AddRef: Option<unsafe extern "C" fn(*mut IEnumExplorerCommand) -> u32>,
    pub(crate) Release: Option<unsafe extern "C" fn(*mut IEnumExplorerCommand) -> u32>,
    pub(crate) Next: Option<
        unsafe extern "C" fn(
            *mut IEnumExplorerCommand,
            u32,
            *mut *mut IExplorerCommand,
            *mut u32,
        ) -> i32,
    >,
    pub(crate) Skip: Option<unsafe extern "C" fn(*mut IEnumExplorerCommand, u32) -> i32>,
    pub(crate) Reset: Option<unsafe extern "C" fn(*mut IEnumExplorerCommand) -> i32>,
    pub(crate) Clone: Option<
        unsafe extern "C" fn(*mut IEnumExplorerCommand, *mut *mut IEnumExplorerCommand) -> i32,
    >,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IExplorerCommand {
    pub(crate) lpVtbl: *mut IExplorerCommandVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IExplorerCommandVtbl {
    pub(crate) QueryInterface:
        Option<unsafe extern "C" fn(*mut IExplorerCommand, *mut _GUID, *mut *mut c_void) -> i32>,
    pub(crate) AddRef: Option<unsafe extern "C" fn(*mut IExplorerCommand) -> u32>,
    pub(crate) Release: Option<unsafe extern "C" fn(*mut IExplorerCommand) -> u32>,
    pub(crate) GetTitle: Option<
        unsafe extern "C" fn(*mut IExplorerCommand, *mut IShellItemArray, *mut *mut u16) -> i32,
    >,
    pub(crate) GetIcon: Option<
        unsafe extern "C" fn(*mut IExplorerCommand, *mut IShellItemArray, *mut *mut u16) -> i32,
    >,
    pub(crate) GetToolTip: Option<
        unsafe extern "C" fn(*mut IExplorerCommand, *mut IShellItemArray, *mut *mut u16) -> i32,
    >,
    pub(crate) GetCanonicalName:
        Option<unsafe extern "C" fn(*mut IExplorerCommand, *mut _GUID) -> i32>,
    pub(crate) GetState: Option<
        unsafe extern "C" fn(*mut IExplorerCommand, *mut IShellItemArray, i32, *mut u32) -> i32,
    >,
    pub(crate) Invoke: Option<
        unsafe extern "C" fn(*mut IExplorerCommand, *mut IShellItemArray, *mut IBindCtx) -> i32,
    >,
    pub(crate) GetFlags: Option<unsafe extern "C" fn(*mut IExplorerCommand, *mut u32) -> i32>,
    pub(crate) EnumSubCommands:
        Option<unsafe extern "C" fn(*mut IExplorerCommand, *mut *mut IEnumExplorerCommand) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IFileOpenDialog {
    pub(crate) lpVtbl: *mut IFileOpenDialogVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IFileOpenDialogVtbl {
    pub(crate) QueryInterface:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut _GUID, *mut *mut c_void) -> i32>,
    pub(crate) AddRef: Option<unsafe extern "C" fn(*mut IFileOpenDialog) -> u32>,
    pub(crate) Release: Option<unsafe extern "C" fn(*mut IFileOpenDialog) -> u32>,
    pub(crate) Show: Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut HWND__) -> i32>,
    pub(crate) SetFileTypes:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, u32, *mut _COMDLG_FILTERSPEC) -> i32>,
    pub(crate) SetFileTypeIndex: Option<unsafe extern "C" fn(*mut IFileOpenDialog, u32) -> i32>,
    pub(crate) GetFileTypeIndex:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut u32) -> i32>,
    pub(crate) Advise:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut IFileDialogEvents, *mut u32) -> i32>,
    pub(crate) Unadvise: Option<unsafe extern "C" fn(*mut IFileOpenDialog, u32) -> i32>,
    pub(crate) SetOptions: Option<unsafe extern "C" fn(*mut IFileOpenDialog, u32) -> i32>,
    pub(crate) GetOptions: Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut u32) -> i32>,
    pub(crate) SetDefaultFolder:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut IShellItem) -> i32>,
    pub(crate) SetFolder:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut IShellItem) -> i32>,
    pub(crate) GetFolder:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut *mut IShellItem) -> i32>,
    pub(crate) GetCurrentSelection:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut *mut IShellItem) -> i32>,
    pub(crate) SetFileName: Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut u16) -> i32>,
    pub(crate) GetFileName:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut *mut u16) -> i32>,
    pub(crate) SetTitle: Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut u16) -> i32>,
    pub(crate) SetOkButtonLabel:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut u16) -> i32>,
    pub(crate) SetFileNameLabel:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut u16) -> i32>,
    pub(crate) GetResult:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut *mut IShellItem) -> i32>,
    pub(crate) AddPlace:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut IShellItem, i32) -> i32>,
    pub(crate) SetDefaultExtension:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut u16) -> i32>,
    pub(crate) Close: Option<unsafe extern "C" fn(*mut IFileOpenDialog, i32) -> i32>,
    pub(crate) SetClientGuid: Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut _GUID) -> i32>,
    pub(crate) ClearClientData: Option<unsafe extern "C" fn(*mut IFileOpenDialog) -> i32>,
    pub(crate) SetFilter:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut IShellItemFilter) -> i32>,
    pub(crate) GetResults:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut *mut IShellItemArray) -> i32>,
    pub(crate) GetSelectedItems:
        Option<unsafe extern "C" fn(*mut IFileOpenDialog, *mut *mut IShellItemArray) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IInspectable {
    pub(crate) lpVtbl: *mut IInspectableVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IInspectableVtbl {
    pub(crate) QueryInterface:
        Option<unsafe extern "C" fn(*mut IInspectable, *mut _GUID, *mut *mut c_void) -> i32>,
    pub(crate) AddRef: Option<unsafe extern "C" fn(*mut IInspectable) -> u32>,
    pub(crate) Release: Option<unsafe extern "C" fn(*mut IInspectable) -> u32>,
    pub(crate) GetIids:
        Option<unsafe extern "C" fn(*mut IInspectable, *mut u32, *mut *mut _GUID) -> i32>,
    pub(crate) GetRuntimeClassName:
        Option<unsafe extern "C" fn(*mut IInspectable, *mut *mut HSTRING__) -> i32>,
    pub(crate) GetTrustLevel: Option<unsafe extern "C" fn(*mut IInspectable, *mut i32) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IShellExtInitVtbl {
    pub(crate) QueryInterface:
        Option<unsafe extern "C" fn(*mut IShellExtInit, *mut _GUID, *mut *mut c_void) -> i32>,
    pub(crate) AddRef: Option<unsafe extern "C" fn(*mut IShellExtInit) -> u32>,
    pub(crate) Release: Option<unsafe extern "C" fn(*mut IShellExtInit) -> u32>,
    pub(crate) Initialize: Option<
        unsafe extern "C" fn(
            *mut IShellExtInit,
            *mut _ITEMIDLIST,
            *mut IDataObject,
            *mut HKEY__,
        ) -> i32,
    >,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IShellItem {
    pub(crate) lpVtbl: *mut IShellItemVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IShellItemArray {
    pub(crate) lpVtbl: *mut IShellItemArrayVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IShellItemArrayVtbl {
    pub(crate) QueryInterface:
        Option<unsafe extern "C" fn(*mut IShellItemArray, *mut _GUID, *mut *mut c_void) -> i32>,
    pub(crate) AddRef: Option<unsafe extern "C" fn(*mut IShellItemArray) -> u32>,
    pub(crate) Release: Option<unsafe extern "C" fn(*mut IShellItemArray) -> u32>,
    pub(crate) BindToHandler: Option<
        unsafe extern "C" fn(
            *mut IShellItemArray,
            *mut IBindCtx,
            *mut _GUID,
            *mut _GUID,
            *mut *mut c_void,
        ) -> i32,
    >,
    pub(crate) GetPropertyStore: Option<
        unsafe extern "C" fn(*mut IShellItemArray, i32, *mut _GUID, *mut *mut c_void) -> i32,
    >,
    pub(crate) GetPropertyDescriptionList: Option<
        unsafe extern "C" fn(
            *mut IShellItemArray,
            *mut _tagpropertykey,
            *mut _GUID,
            *mut *mut c_void,
        ) -> i32,
    >,
    pub(crate) GetAttributes:
        Option<unsafe extern "C" fn(*mut IShellItemArray, i32, u32, *mut u32) -> i32>,
    pub(crate) GetCount: Option<unsafe extern "C" fn(*mut IShellItemArray, *mut u32) -> i32>,
    pub(crate) GetItemAt:
        Option<unsafe extern "C" fn(*mut IShellItemArray, u32, *mut *mut IShellItem) -> i32>,
    pub(crate) EnumItems:
        Option<unsafe extern "C" fn(*mut IShellItemArray, *mut *mut IEnumShellItems) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IShellItemVtbl {
    pub(crate) QueryInterface:
        Option<unsafe extern "C" fn(*mut IShellItem, *mut _GUID, *mut *mut c_void) -> i32>,
    pub(crate) AddRef: Option<unsafe extern "C" fn(*mut IShellItem) -> u32>,
    pub(crate) Release: Option<unsafe extern "C" fn(*mut IShellItem) -> u32>,
    pub(crate) BindToHandler: Option<
        unsafe extern "C" fn(
            *mut IShellItem,
            *mut IBindCtx,
            *mut _GUID,
            *mut _GUID,
            *mut *mut c_void,
        ) -> i32,
    >,
    pub(crate) GetParent:
        Option<unsafe extern "C" fn(*mut IShellItem, *mut *mut IShellItem) -> i32>,
    pub(crate) GetDisplayName:
        Option<unsafe extern "C" fn(*mut IShellItem, i32, *mut *mut u16) -> i32>,
    pub(crate) GetAttributes: Option<unsafe extern "C" fn(*mut IShellItem, u32, *mut u32) -> i32>,
    pub(crate) Compare:
        Option<unsafe extern "C" fn(*mut IShellItem, *mut IShellItem, u32, *mut i32) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct WINTRUST_FILE_INFO_ {
    pub(crate) cbStruct: u32,
    pub(crate) pcwszFilePath: *mut u16,
    pub(crate) hFile: *mut c_void,
    pub(crate) pgKnownSubject: *mut _GUID,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _BLENDFUNCTION {
    pub(crate) BlendOp: u8,
    pub(crate) BlendFlags: u8,
    pub(crate) SourceConstantAlpha: u8,
    pub(crate) AlphaFormat: u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _BY_HANDLE_FILE_INFORMATION {
    pub(crate) dwFileAttributes: u32,
    pub(crate) ftCreationTime: _FILETIME,
    pub(crate) ftLastAccessTime: _FILETIME,
    pub(crate) ftLastWriteTime: _FILETIME,
    pub(crate) dwVolumeSerialNumber: u32,
    pub(crate) nFileSizeHigh: u32,
    pub(crate) nFileSizeLow: u32,
    pub(crate) nNumberOfLinks: u32,
    pub(crate) nFileIndexHigh: u32,
    pub(crate) nFileIndexLow: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _CERT_CONTEXT {
    pub(crate) dwCertEncodingType: u32,
    pub(crate) pbCertEncoded: *mut u8,
    pub(crate) cbCertEncoded: u32,
    pub(crate) pCertInfo: *mut _CERT_INFO,
    pub(crate) hCertStore: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _CERT_INFO {
    pub(crate) dwVersion: u32,
    pub(crate) SerialNumber: _CRYPTOAPI_BLOB,
    pub(crate) SignatureAlgorithm: _CRYPT_ALGORITHM_IDENTIFIER,
    pub(crate) Issuer: _CRYPTOAPI_BLOB,
    pub(crate) NotBefore: _FILETIME,
    pub(crate) NotAfter: _FILETIME,
    pub(crate) Subject: _CRYPTOAPI_BLOB,
    pub(crate) SubjectPublicKeyInfo: _CERT_PUBLIC_KEY_INFO,
    pub(crate) IssuerUniqueId: _CRYPT_BIT_BLOB,
    pub(crate) SubjectUniqueId: _CRYPT_BIT_BLOB,
    pub(crate) cExtension: u32,
    pub(crate) rgExtension: *mut _CERT_EXTENSION,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _CERT_PUBLIC_KEY_INFO {
    pub(crate) Algorithm: _CRYPT_ALGORITHM_IDENTIFIER,
    pub(crate) PublicKey: _CRYPT_BIT_BLOB,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _CMINVOKECOMMANDINFO {
    pub(crate) cbSize: u32,
    pub(crate) fMask: u32,
    pub(crate) hwnd: *mut HWND__,
    pub(crate) lpVerb: *mut i8,
    pub(crate) lpParameters: *mut i8,
    pub(crate) lpDirectory: *mut i8,
    pub(crate) nShow: i32,
    pub(crate) dwHotKey: u32,
    pub(crate) hIcon: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _CMINVOKECOMMANDINFOEX {
    pub(crate) cbSize: u32,
    pub(crate) fMask: u32,
    pub(crate) hwnd: *mut HWND__,
    pub(crate) lpVerb: *mut i8,
    pub(crate) lpParameters: *mut i8,
    pub(crate) lpDirectory: *mut i8,
    pub(crate) nShow: i32,
    pub(crate) dwHotKey: u32,
    pub(crate) hIcon: *mut c_void,
    pub(crate) lpTitle: *mut i8,
    pub(crate) lpVerbW: *mut u16,
    pub(crate) lpParametersW: *mut u16,
    pub(crate) lpDirectoryW: *mut u16,
    pub(crate) lpTitleW: *mut u16,
    pub(crate) ptInvoke: tagPOINT,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _CRYPTOAPI_BLOB {
    pub(crate) cbData: u32,
    pub(crate) pbData: *mut u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _CRYPT_ALGORITHM_IDENTIFIER {
    pub(crate) pszObjId: *mut i8,
    pub(crate) Parameters: _CRYPTOAPI_BLOB,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _CRYPT_BIT_BLOB {
    pub(crate) cbData: u32,
    pub(crate) pbData: *mut u8,
    pub(crate) cUnusedBits: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _CRYPT_PROVIDER_CERT {
    pub(crate) cbStruct: u32,
    pub(crate) pCert: *mut _CERT_CONTEXT,
    pub(crate) fCommercial: i32,
    pub(crate) fTrustedRoot: i32,
    pub(crate) fSelfSigned: i32,
    pub(crate) fTestCert: i32,
    pub(crate) dwRevokedReason: u32,
    pub(crate) dwConfidence: u32,
    pub(crate) dwError: u32,
    pub(crate) pTrustListContext: *mut _CTL_CONTEXT,
    pub(crate) fTrustListSignerCert: i32,
    pub(crate) pCtlContext: *mut _CTL_CONTEXT,
    pub(crate) dwCtlError: u32,
    pub(crate) fIsCyclic: i32,
    pub(crate) pChainElement: *mut _CERT_CHAIN_ELEMENT,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _CRYPT_PROVIDER_SGNR {
    pub(crate) cbStruct: u32,
    pub(crate) sftVerifyAsOf: _FILETIME,
    pub(crate) csCertChain: u32,
    pub(crate) pasCertChain: *mut _CRYPT_PROVIDER_CERT,
    pub(crate) dwSignerType: u32,
    pub(crate) psSigner: *mut _CMSG_SIGNER_INFO,
    pub(crate) dwError: u32,
    pub(crate) csCounterSigners: u32,
    pub(crate) pasCounterSigners: *mut _CRYPT_PROVIDER_SGNR,
    pub(crate) pChainContext: *mut _CERT_CHAIN_CONTEXT,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _FILETIME {
    pub(crate) dwLowDateTime: u32,
    pub(crate) dwHighDateTime: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _FILE_BASIC_INFO {
    pub(crate) CreationTime: _LARGE_INTEGER,
    pub(crate) LastAccessTime: _LARGE_INTEGER,
    pub(crate) LastWriteTime: _LARGE_INTEGER,
    pub(crate) ChangeTime: _LARGE_INTEGER,
    pub(crate) FileAttributes: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _GUID {
    pub(crate) Data1: u32,
    pub(crate) Data2: u16,
    pub(crate) Data3: u16,
    pub(crate) Data4: [u8; 8],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _HD_ITEMW {
    pub(crate) mask: u32,
    pub(crate) cxy: i32,
    pub(crate) pszText: *mut u16,
    pub(crate) hbm: *mut HBITMAP__,
    pub(crate) cchTextMax: i32,
    pub(crate) fmt: i32,
    pub(crate) lParam: isize,
    pub(crate) iImage: i32,
    pub(crate) iOrder: i32,
    pub(crate) r#type: u32,
    pub(crate) pvFilter: *mut c_void,
    pub(crate) state: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _HEAP_OPTIMIZE_RESOURCES_INFORMATION {
    pub(crate) Version: u32,
    pub(crate) Flags: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _ICONINFO {
    pub(crate) fIcon: i32,
    pub(crate) xHotspot: u32,
    pub(crate) yHotspot: u32,
    pub(crate) hbmMask: *mut HBITMAP__,
    pub(crate) hbmColor: *mut HBITMAP__,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union _LARGE_INTEGER {
    pub(crate) anon: _LARGE_INTEGER_anon,
    pub(crate) u: _LARGE_INTEGER_u,
    pub(crate) QuadPart: i64,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _LARGE_INTEGER_anon {
    pub(crate) LowPart: u32,
    pub(crate) HighPart: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _LARGE_INTEGER_u {
    pub(crate) LowPart: u32,
    pub(crate) HighPart: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _MEMORYSTATUSEX {
    pub(crate) dwLength: u32,
    pub(crate) dwMemoryLoad: u32,
    pub(crate) ullTotalPhys: u64,
    pub(crate) ullAvailPhys: u64,
    pub(crate) ullTotalPageFile: u64,
    pub(crate) ullAvailPageFile: u64,
    pub(crate) ullTotalVirtual: u64,
    pub(crate) ullAvailVirtual: u64,
    pub(crate) ullAvailExtendedVirtual: u64,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _MEMORY_BASIC_INFORMATION {
    pub(crate) BaseAddress: *mut c_void,
    pub(crate) AllocationBase: *mut c_void,
    pub(crate) AllocationProtect: u32,
    pub(crate) PartitionId: u16,
    pub(crate) RegionSize: usize,
    pub(crate) State: u32,
    pub(crate) Protect: u32,
    pub(crate) Type: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _OSVERSIONINFOW {
    pub(crate) dwOSVersionInfoSize: u32,
    pub(crate) dwMajorVersion: u32,
    pub(crate) dwMinorVersion: u32,
    pub(crate) dwBuildNumber: u32,
    pub(crate) dwPlatformId: u32,
    pub(crate) szCSDVersion: [u16; 128],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _OVERLAPPED {
    pub(crate) Internal: usize,
    pub(crate) InternalHigh: usize,
    pub(crate) anon: _OVERLAPPED_anon,
    pub(crate) hEvent: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union _OVERLAPPED_anon {
    pub(crate) anon: _OVERLAPPED_anon_anon,
    pub(crate) Pointer: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _OVERLAPPED_anon_anon {
    pub(crate) Offset: u32,
    pub(crate) OffsetHigh: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _PROCESS_INFORMATION {
    pub(crate) hProcess: *mut c_void,
    pub(crate) hThread: *mut c_void,
    pub(crate) dwProcessId: u32,
    pub(crate) dwThreadId: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _RTL_CONDITION_VARIABLE {
    pub(crate) Ptr: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _RTL_CRITICAL_SECTION {
    pub(crate) DebugInfo: *mut _RTL_CRITICAL_SECTION_DEBUG,
    pub(crate) LockCount: i32,
    pub(crate) RecursionCount: i32,
    pub(crate) OwningThread: *mut c_void,
    pub(crate) LockSemaphore: *mut c_void,
    pub(crate) SpinCount: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _RTL_SRWLOCK {
    pub(crate) Ptr: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _SHELLEXECUTEINFOW {
    pub(crate) cbSize: u32,
    pub(crate) fMask: u32,
    pub(crate) hwnd: *mut HWND__,
    pub(crate) lpVerb: *mut u16,
    pub(crate) lpFile: *mut u16,
    pub(crate) lpParameters: *mut u16,
    pub(crate) lpDirectory: *mut u16,
    pub(crate) nShow: i32,
    pub(crate) hInstApp: *mut HINSTANCE__,
    pub(crate) lpIDList: *mut _ITEMIDLIST,
    pub(crate) lpClass: *mut u16,
    pub(crate) hkeyClass: *mut HKEY__,
    pub(crate) dwHotKey: u32,
    pub(crate) hIcon: *mut c_void,
    pub(crate) hProcess: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _STARTUPINFOA {
    pub(crate) cb: u32,
    pub(crate) lpReserved: *mut i8,
    pub(crate) lpDesktop: *mut i8,
    pub(crate) lpTitle: *mut i8,
    pub(crate) dwX: u32,
    pub(crate) dwY: u32,
    pub(crate) dwXSize: u32,
    pub(crate) dwYSize: u32,
    pub(crate) dwXCountChars: u32,
    pub(crate) dwYCountChars: u32,
    pub(crate) dwFillAttribute: u32,
    pub(crate) dwFlags: u32,
    pub(crate) wShowWindow: u16,
    pub(crate) cbReserved2: u16,
    pub(crate) lpReserved2: *mut u8,
    pub(crate) hStdInput: *mut c_void,
    pub(crate) hStdOutput: *mut c_void,
    pub(crate) hStdError: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _STARTUPINFOEXW {
    pub(crate) StartupInfo: _STARTUPINFOW,
    pub(crate) lpAttributeList: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _STARTUPINFOW {
    pub(crate) cb: u32,
    pub(crate) lpReserved: *mut u16,
    pub(crate) lpDesktop: *mut u16,
    pub(crate) lpTitle: *mut u16,
    pub(crate) dwX: u32,
    pub(crate) dwY: u32,
    pub(crate) dwXSize: u32,
    pub(crate) dwYSize: u32,
    pub(crate) dwXCountChars: u32,
    pub(crate) dwYCountChars: u32,
    pub(crate) dwFillAttribute: u32,
    pub(crate) dwFlags: u32,
    pub(crate) wShowWindow: u16,
    pub(crate) cbReserved2: u16,
    pub(crate) lpReserved2: *mut u8,
    pub(crate) hStdInput: *mut c_void,
    pub(crate) hStdOutput: *mut c_void,
    pub(crate) hStdError: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _SYSTEM_INFO {
    pub(crate) anon: _SYSTEM_INFO_anon,
    pub(crate) dwPageSize: u32,
    pub(crate) lpMinimumApplicationAddress: *mut c_void,
    pub(crate) lpMaximumApplicationAddress: *mut c_void,
    pub(crate) dwActiveProcessorMask: usize,
    pub(crate) dwNumberOfProcessors: u32,
    pub(crate) dwProcessorType: u32,
    pub(crate) dwAllocationGranularity: u32,
    pub(crate) wProcessorLevel: u16,
    pub(crate) wProcessorRevision: u16,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union _SYSTEM_INFO_anon {
    pub(crate) dwOemId: u32,
    pub(crate) anon: _SYSTEM_INFO_anon_anon,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _SYSTEM_INFO_anon_anon {
    pub(crate) wProcessorArchitecture: u16,
    pub(crate) wReserved: u16,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _WIN32_FILE_ATTRIBUTE_DATA {
    pub(crate) dwFileAttributes: u32,
    pub(crate) ftCreationTime: _FILETIME,
    pub(crate) ftLastAccessTime: _FILETIME,
    pub(crate) ftLastWriteTime: _FILETIME,
    pub(crate) nFileSizeHigh: u32,
    pub(crate) nFileSizeLow: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _WIN32_FIND_DATAA {
    pub(crate) dwFileAttributes: u32,
    pub(crate) ftCreationTime: _FILETIME,
    pub(crate) ftLastAccessTime: _FILETIME,
    pub(crate) ftLastWriteTime: _FILETIME,
    pub(crate) nFileSizeHigh: u32,
    pub(crate) nFileSizeLow: u32,
    pub(crate) dwReserved0: u32,
    pub(crate) dwReserved1: u32,
    pub(crate) cFileName: [i8; 260],
    pub(crate) cAlternateFileName: [i8; 14],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _WIN32_FIND_DATAW {
    pub(crate) dwFileAttributes: u32,
    pub(crate) ftCreationTime: _FILETIME,
    pub(crate) ftLastAccessTime: _FILETIME,
    pub(crate) ftLastWriteTime: _FILETIME,
    pub(crate) nFileSizeHigh: u32,
    pub(crate) nFileSizeLow: u32,
    pub(crate) dwReserved0: u32,
    pub(crate) dwReserved1: u32,
    pub(crate) cFileName: [u16; 260],
    pub(crate) cAlternateFileName: [u16; 14],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _WINHTTP_URL_COMPONENTS {
    pub(crate) dwStructSize: u32,
    pub(crate) lpszScheme: *mut u16,
    pub(crate) dwSchemeLength: u32,
    pub(crate) nScheme: i32,
    pub(crate) lpszHostName: *mut u16,
    pub(crate) dwHostNameLength: u32,
    pub(crate) nPort: u16,
    pub(crate) lpszUserName: *mut u16,
    pub(crate) dwUserNameLength: u32,
    pub(crate) lpszPassword: *mut u16,
    pub(crate) dwPasswordLength: u32,
    pub(crate) lpszUrlPath: *mut u16,
    pub(crate) dwUrlPathLength: u32,
    pub(crate) lpszExtraInfo: *mut u16,
    pub(crate) dwExtraInfoLength: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _WINTRUST_DATA {
    pub(crate) cbStruct: u32,
    pub(crate) pPolicyCallbackData: *mut c_void,
    pub(crate) pSIPClientData: *mut c_void,
    pub(crate) dwUIChoice: u32,
    pub(crate) fdwRevocationChecks: u32,
    pub(crate) dwUnionChoice: u32,
    pub(crate) anon: _WINTRUST_DATA_anon,
    pub(crate) dwStateAction: u32,
    pub(crate) hWVTStateData: *mut c_void,
    pub(crate) pwszURLReference: *mut u16,
    pub(crate) dwProvFlags: u32,
    pub(crate) dwUIContext: u32,
    pub(crate) pSignatureSettings: *mut WINTRUST_SIGNATURE_SETTINGS_,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union _WINTRUST_DATA_anon {
    pub(crate) pFile: *mut WINTRUST_FILE_INFO_,
    pub(crate) pCatalog: *mut WINTRUST_CATALOG_INFO_,
    pub(crate) pBlob: *mut WINTRUST_BLOB_INFO_,
    pub(crate) pSgnr: *mut WINTRUST_SGNR_INFO_,
    pub(crate) pCert: *mut WINTRUST_CERT_INFO_,
    pub(crate) pDetachedSig: *mut WINTRUST_DETACHED_SIG_INFO_,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress {
pub(crate) lpVtbl: *mut __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgressVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgressVtbl {
pub(crate) QueryInterface: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress, *mut _GUID, *mut *mut c_void) -> i32>,
pub(crate) AddRef: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> u32>,
pub(crate) Release: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> u32>,
pub(crate) Invoke: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress, *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress, i32) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress {
pub(crate) lpVtbl: *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgressVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgressVtbl {
pub(crate) QueryInterface: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress, *mut _GUID, *mut *mut c_void) -> i32>,
pub(crate) AddRef: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> u32>,
pub(crate) Release: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> u32>,
pub(crate) GetIids: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress, *mut u32, *mut *mut _GUID) -> i32>,
pub(crate) GetRuntimeClassName: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress, *mut *mut HSTRING__) -> i32>,
pub(crate) GetTrustLevel: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress, *mut i32) -> i32>,
pub(crate) put_Progress: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress, *mut __FIAsyncOperationProgressHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) get_Progress: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress, *mut *mut __FIAsyncOperationProgressHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) put_Completed: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress, *mut __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) get_Completed: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress, *mut *mut __FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) GetResults: Option<unsafe extern "C" fn(*mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress, *mut *mut __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResult) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __FIIterable_1_Windows__CApplicationModel__CPackage {
    pub(crate) lpVtbl: *mut __FIIterable_1_Windows__CApplicationModel__CPackageVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __FIIterable_1_Windows__CApplicationModel__CPackageVtbl {
    pub(crate) QueryInterface: Option<
        unsafe extern "C" fn(
            *mut __FIIterable_1_Windows__CApplicationModel__CPackage,
            *mut _GUID,
            *mut *mut c_void,
        ) -> i32,
    >,
    pub(crate) AddRef: Option<
        unsafe extern "C" fn(*mut __FIIterable_1_Windows__CApplicationModel__CPackage) -> u32,
    >,
    pub(crate) Release: Option<
        unsafe extern "C" fn(*mut __FIIterable_1_Windows__CApplicationModel__CPackage) -> u32,
    >,
    pub(crate) GetIids: Option<
        unsafe extern "C" fn(
            *mut __FIIterable_1_Windows__CApplicationModel__CPackage,
            *mut u32,
            *mut *mut _GUID,
        ) -> i32,
    >,
    pub(crate) GetRuntimeClassName: Option<
        unsafe extern "C" fn(
            *mut __FIIterable_1_Windows__CApplicationModel__CPackage,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) GetTrustLevel: Option<
        unsafe extern "C" fn(
            *mut __FIIterable_1_Windows__CApplicationModel__CPackage,
            *mut i32,
        ) -> i32,
    >,
    pub(crate) First: Option<
        unsafe extern "C" fn(
            *mut __FIIterable_1_Windows__CApplicationModel__CPackage,
            *mut *mut __FIIterator_1_Windows__CApplicationModel__CPackage,
        ) -> i32,
    >,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __FIIterator_1_Windows__CApplicationModel__CPackage {
    pub(crate) lpVtbl: *mut __FIIterator_1_Windows__CApplicationModel__CPackageVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __FIIterator_1_Windows__CApplicationModel__CPackageVtbl {
    pub(crate) QueryInterface: Option<
        unsafe extern "C" fn(
            *mut __FIIterator_1_Windows__CApplicationModel__CPackage,
            *mut _GUID,
            *mut *mut c_void,
        ) -> i32,
    >,
    pub(crate) AddRef: Option<
        unsafe extern "C" fn(*mut __FIIterator_1_Windows__CApplicationModel__CPackage) -> u32,
    >,
    pub(crate) Release: Option<
        unsafe extern "C" fn(*mut __FIIterator_1_Windows__CApplicationModel__CPackage) -> u32,
    >,
    pub(crate) GetIids: Option<
        unsafe extern "C" fn(
            *mut __FIIterator_1_Windows__CApplicationModel__CPackage,
            *mut u32,
            *mut *mut _GUID,
        ) -> i32,
    >,
    pub(crate) GetRuntimeClassName: Option<
        unsafe extern "C" fn(
            *mut __FIIterator_1_Windows__CApplicationModel__CPackage,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) GetTrustLevel: Option<
        unsafe extern "C" fn(
            *mut __FIIterator_1_Windows__CApplicationModel__CPackage,
            *mut i32,
        ) -> i32,
    >,
    pub(crate) get_Current: Option<
        unsafe extern "C" fn(
            *mut __FIIterator_1_Windows__CApplicationModel__CPackage,
            *mut *mut __x_ABI_CWindows_CApplicationModel_CIPackage,
        ) -> i32,
    >,
    pub(crate) get_HasCurrent: Option<
        unsafe extern "C" fn(
            *mut __FIIterator_1_Windows__CApplicationModel__CPackage,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) MoveNext: Option<
        unsafe extern "C" fn(
            *mut __FIIterator_1_Windows__CApplicationModel__CPackage,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) GetMany: Option<
        unsafe extern "C" fn(
            *mut __FIIterator_1_Windows__CApplicationModel__CPackage,
            u32,
            *mut *mut __x_ABI_CWindows_CApplicationModel_CIPackage,
            *mut u32,
        ) -> i32,
    >,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CApplicationModel_CIPackage {
    pub(crate) lpVtbl: *mut __x_ABI_CWindows_CApplicationModel_CIPackageVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CApplicationModel_CIPackage3 {
    pub(crate) lpVtbl: *mut __x_ABI_CWindows_CApplicationModel_CIPackage3Vtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CApplicationModel_CIPackage3Vtbl {
pub(crate) QueryInterface: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage3, *mut _GUID, *mut *mut c_void) -> i32>,
pub(crate) AddRef: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage3) -> u32>,
pub(crate) Release: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage3) -> u32>,
pub(crate) GetIids: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage3, *mut u32, *mut *mut _GUID) -> i32>,
pub(crate) GetRuntimeClassName: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage3, *mut *mut HSTRING__) -> i32>,
pub(crate) GetTrustLevel: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage3, *mut i32) -> i32>,
pub(crate) get_Status: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage3, *mut *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus) -> i32>,
pub(crate) get_InstalledDate: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage3, *mut __x_ABI_CWindows_CFoundation_CDateTime) -> i32>,
pub(crate) GetAppListEntriesAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage3, *mut *mut __FIAsyncOperation_1___FIVectorView_1_Windows__CApplicationModel__CCore__CAppListEntry) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CApplicationModel_CIPackage8 {
    pub(crate) lpVtbl: *mut __x_ABI_CWindows_CApplicationModel_CIPackage8Vtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CApplicationModel_CIPackage8Vtbl {
    pub(crate) QueryInterface: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage8,
            *mut _GUID,
            *mut *mut c_void,
        ) -> i32,
    >,
    pub(crate) AddRef:
        Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage8) -> u32>,
    pub(crate) Release:
        Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage8) -> u32>,
    pub(crate) GetIids: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage8,
            *mut u32,
            *mut *mut _GUID,
        ) -> i32,
    >,
    pub(crate) GetRuntimeClassName: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage8,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) GetTrustLevel: Option<
        unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage8, *mut i32) -> i32,
    >,
    pub(crate) get_EffectiveExternalLocation: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage8,
            *mut *mut __x_ABI_CWindows_CStorage_CIStorageFolder,
        ) -> i32,
    >,
    pub(crate) get_MachineExternalLocation: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage8,
            *mut *mut __x_ABI_CWindows_CStorage_CIStorageFolder,
        ) -> i32,
    >,
    pub(crate) get_UserExternalLocation: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage8,
            *mut *mut __x_ABI_CWindows_CStorage_CIStorageFolder,
        ) -> i32,
    >,
    pub(crate) get_InstalledPath: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage8,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_MutablePath: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage8,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_EffectivePath: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage8,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_EffectiveExternalPath: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage8,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_MachineExternalPath: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage8,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_UserExternalPath: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage8,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) GetLogoAsRandomAccessStreamReference: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage8,
            __x_ABI_CWindows_CFoundation_CSize,
            *mut *mut __x_ABI_CWindows_CStorage_CStreams_CIRandomAccessStreamReference,
        ) -> i32,
    >,
    pub(crate) GetAppListEntries: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage8,
            *mut *mut __FIVectorView_1_Windows__CApplicationModel__CCore__CAppListEntry,
        ) -> i32,
    >,
    pub(crate) get_IsStub: Option<
        unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage8, *mut u8) -> i32,
    >,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CApplicationModel_CIPackageId {
    pub(crate) lpVtbl: *mut __x_ABI_CWindows_CApplicationModel_CIPackageIdVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CApplicationModel_CIPackageIdVtbl {
    pub(crate) QueryInterface: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageId,
            *mut _GUID,
            *mut *mut c_void,
        ) -> i32,
    >,
    pub(crate) AddRef:
        Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackageId) -> u32>,
    pub(crate) Release:
        Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackageId) -> u32>,
    pub(crate) GetIids: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageId,
            *mut u32,
            *mut *mut _GUID,
        ) -> i32,
    >,
    pub(crate) GetRuntimeClassName: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageId,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) GetTrustLevel: Option<
        unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackageId, *mut i32) -> i32,
    >,
    pub(crate) get_Name: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageId,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_Version: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageId,
            *mut __x_ABI_CWindows_CApplicationModel_CPackageVersion,
        ) -> i32,
    >,
    pub(crate) get_Architecture: Option<
        unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackageId, *mut i32) -> i32,
    >,
    pub(crate) get_ResourceId: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageId,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_Publisher: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageId,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_PublisherId: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageId,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_FullName: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageId,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_FamilyName: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageId,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CApplicationModel_CIPackageStatus {
    pub(crate) lpVtbl: *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatusVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CApplicationModel_CIPackageStatusVtbl {
    pub(crate) QueryInterface: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut _GUID,
            *mut *mut c_void,
        ) -> i32,
    >,
    pub(crate) AddRef: Option<
        unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus) -> u32,
    >,
    pub(crate) Release: Option<
        unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus) -> u32,
    >,
    pub(crate) GetIids: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut u32,
            *mut *mut _GUID,
        ) -> i32,
    >,
    pub(crate) GetRuntimeClassName: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) GetTrustLevel: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut i32,
        ) -> i32,
    >,
    pub(crate) VerifyIsOK: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) get_NotAvailable: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) get_PackageOffline: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) get_DataOffline: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) get_Disabled: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) get_NeedsRemediation: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) get_LicenseIssue: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) get_Modified: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) get_Tampered: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) get_DependencyIssue: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) get_Servicing: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) get_DeploymentInProgress: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackageStatus,
            *mut u8,
        ) -> i32,
    >,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CApplicationModel_CIPackageVtbl {
    pub(crate) QueryInterface: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage,
            *mut _GUID,
            *mut *mut c_void,
        ) -> i32,
    >,
    pub(crate) AddRef:
        Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage) -> u32>,
    pub(crate) Release:
        Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage) -> u32>,
    pub(crate) GetIids: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage,
            *mut u32,
            *mut *mut _GUID,
        ) -> i32,
    >,
    pub(crate) GetRuntimeClassName: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) GetTrustLevel: Option<
        unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage, *mut i32) -> i32,
    >,
    pub(crate) get_Id: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage,
            *mut *mut __x_ABI_CWindows_CApplicationModel_CIPackageId,
        ) -> i32,
    >,
    pub(crate) get_InstalledLocation: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage,
            *mut *mut __x_ABI_CWindows_CStorage_CIStorageFolder,
        ) -> i32,
    >,
    pub(crate) get_IsFramework: Option<
        unsafe extern "C" fn(*mut __x_ABI_CWindows_CApplicationModel_CIPackage, *mut u8) -> i32,
    >,
    pub(crate) get_Dependencies: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CApplicationModel_CIPackage,
            *mut *mut __FIVectorView_1_Windows__CApplicationModel__CPackage,
        ) -> i32,
    >,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CFoundation_CIUriRuntimeClass {
    pub(crate) lpVtbl: *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClassVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactory {
    pub(crate) lpVtbl: *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactoryVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactoryVtbl {
    pub(crate) QueryInterface: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactory,
            *mut _GUID,
            *mut *mut c_void,
        ) -> i32,
    >,
    pub(crate) AddRef: Option<
        unsafe extern "C" fn(*mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactory) -> u32,
    >,
    pub(crate) Release: Option<
        unsafe extern "C" fn(*mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactory) -> u32,
    >,
    pub(crate) GetIids: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactory,
            *mut u32,
            *mut *mut _GUID,
        ) -> i32,
    >,
    pub(crate) GetRuntimeClassName: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactory,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) GetTrustLevel: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactory,
            *mut i32,
        ) -> i32,
    >,
    pub(crate) CreateUri: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactory,
            *mut HSTRING__,
            *mut *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
        ) -> i32,
    >,
    pub(crate) CreateWithRelativeUri: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactory,
            *mut HSTRING__,
            *mut HSTRING__,
            *mut *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
        ) -> i32,
    >,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CFoundation_CIUriRuntimeClassVtbl {
    pub(crate) QueryInterface: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut _GUID,
            *mut *mut c_void,
        ) -> i32,
    >,
    pub(crate) AddRef:
        Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass) -> u32>,
    pub(crate) Release:
        Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass) -> u32>,
    pub(crate) GetIids: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut u32,
            *mut *mut _GUID,
        ) -> i32,
    >,
    pub(crate) GetRuntimeClassName: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) GetTrustLevel: Option<
        unsafe extern "C" fn(*mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass, *mut i32) -> i32,
    >,
    pub(crate) get_AbsoluteUri: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_DisplayUri: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_Domain: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_Extension: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_Fragment: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_Host: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_Password: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_Path: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_Query: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_QueryParsed: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut *mut __x_ABI_CWindows_CFoundation_CIWwwFormUrlDecoderRuntimeClass,
        ) -> i32,
    >,
    pub(crate) get_RawUri: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_SchemeName: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_UserName: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_Port: Option<
        unsafe extern "C" fn(*mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass, *mut i32) -> i32,
    >,
    pub(crate) get_Suspicious: Option<
        unsafe extern "C" fn(*mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass, *mut u8) -> i32,
    >,
    pub(crate) Equals: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) CombineUri: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
            *mut HSTRING__,
            *mut *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
        ) -> i32,
    >,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResult {
    pub(crate) lpVtbl: *mut __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResultVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResultVtbl {
    pub(crate) QueryInterface: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResult,
            *mut _GUID,
            *mut *mut c_void,
        ) -> i32,
    >,
    pub(crate) AddRef: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResult,
        ) -> u32,
    >,
    pub(crate) Release: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResult,
        ) -> u32,
    >,
    pub(crate) GetIids: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResult,
            *mut u32,
            *mut *mut _GUID,
        ) -> i32,
    >,
    pub(crate) GetRuntimeClassName: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResult,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) GetTrustLevel: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResult,
            *mut i32,
        ) -> i32,
    >,
    pub(crate) get_ErrorText: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResult,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) get_ActivityId: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResult,
            *mut _GUID,
        ) -> i32,
    >,
    pub(crate) get_ExtendedErrorCode: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResult,
            *mut i32,
        ) -> i32,
    >,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager {
    pub(crate) lpVtbl: *mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManagerVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2 {
    pub(crate) lpVtbl: *mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2Vtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2Vtbl {
pub(crate) QueryInterface: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2, *mut _GUID, *mut *mut c_void) -> i32>,
pub(crate) AddRef: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2) -> u32>,
pub(crate) Release: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2) -> u32>,
pub(crate) GetIids: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2, *mut u32, *mut *mut _GUID) -> i32>,
pub(crate) GetRuntimeClassName: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2, *mut *mut HSTRING__) -> i32>,
pub(crate) GetTrustLevel: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2, *mut i32) -> i32>,
pub(crate) RemovePackageWithOptionsAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2, *mut HSTRING__, i32, *mut *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) StagePackageWithOptionsAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2, *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass, *mut __FIIterable_1_Windows__CFoundation__CUri, i32, *mut *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) RegisterPackageByFullNameAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2, *mut HSTRING__, *mut __FIIterable_1_HSTRING, i32, *mut *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) FindPackagesWithPackageTypes: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2, i32, *mut *mut __FIIterable_1_Windows__CApplicationModel__CPackage) -> i32>,
pub(crate) FindPackagesByUserSecurityIdWithPackageTypes: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2, *mut HSTRING__, i32, *mut *mut __FIIterable_1_Windows__CApplicationModel__CPackage) -> i32>,
pub(crate) FindPackagesByNamePublisherWithPackageTypes: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2, *mut HSTRING__, *mut HSTRING__, i32, *mut *mut __FIIterable_1_Windows__CApplicationModel__CPackage) -> i32>,
pub(crate) FindPackagesByUserSecurityIdNamePublisherWithPackageTypes: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2, *mut HSTRING__, *mut HSTRING__, *mut HSTRING__, i32, *mut *mut __FIIterable_1_Windows__CApplicationModel__CPackage) -> i32>,
pub(crate) FindPackagesByPackageFamilyNameWithPackageTypes: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2, *mut HSTRING__, i32, *mut *mut __FIIterable_1_Windows__CApplicationModel__CPackage) -> i32>,
pub(crate) FindPackagesByUserSecurityIdPackageFamilyNameWithPackageTypes: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2, *mut HSTRING__, *mut HSTRING__, i32, *mut *mut __FIIterable_1_Windows__CApplicationModel__CPackage) -> i32>,
pub(crate) StageUserDataAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2, *mut HSTRING__, *mut *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9 {
    pub(crate) lpVtbl: *mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9Vtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9Vtbl {
pub(crate) QueryInterface: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9, *mut _GUID, *mut *mut c_void) -> i32>,
pub(crate) AddRef: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9) -> u32>,
pub(crate) Release: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9) -> u32>,
pub(crate) GetIids: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9, *mut u32, *mut *mut _GUID) -> i32>,
pub(crate) GetRuntimeClassName: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9, *mut *mut HSTRING__) -> i32>,
pub(crate) GetTrustLevel: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9, *mut i32) -> i32>,
pub(crate) FindProvisionedPackages: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9, *mut *mut __FIVector_1_Windows__CApplicationModel__CPackage) -> i32>,
pub(crate) AddPackageByUriAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9, *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass, *mut __x_ABI_CWindows_CManagement_CDeployment_CIAddPackageOptions, *mut *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) StagePackageByUriAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9, *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass, *mut __x_ABI_CWindows_CManagement_CDeployment_CIStagePackageOptions, *mut *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) RegisterPackageByUriAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9, *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass, *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions, *mut *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) RegisterPackagesByFullNameAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9, *mut __FIIterable_1_HSTRING, *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions, *mut *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) SetPackageStubPreference: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9, *mut HSTRING__, i32) -> i32>,
pub(crate) GetPackageStubPreference: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9, *mut HSTRING__, *mut i32) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CManagement_CDeployment_CIPackageManagerVtbl {
pub(crate) QueryInterface: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut _GUID, *mut *mut c_void) -> i32>,
pub(crate) AddRef: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager) -> u32>,
pub(crate) Release: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager) -> u32>,
pub(crate) GetIids: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut u32, *mut *mut _GUID) -> i32>,
pub(crate) GetRuntimeClassName: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut *mut HSTRING__) -> i32>,
pub(crate) GetTrustLevel: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut i32) -> i32>,
pub(crate) AddPackageAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass, *mut __FIIterable_1_Windows__CFoundation__CUri, i32, *mut *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) UpdatePackageAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass, *mut __FIIterable_1_Windows__CFoundation__CUri, i32, *mut *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) RemovePackageAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut HSTRING__, *mut *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) StagePackageAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass, *mut __FIIterable_1_Windows__CFoundation__CUri, *mut *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) RegisterPackageAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass, *mut __FIIterable_1_Windows__CFoundation__CUri, i32, *mut *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) FindPackages: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut *mut __FIIterable_1_Windows__CApplicationModel__CPackage) -> i32>,
pub(crate) FindPackagesByUserSecurityId: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut HSTRING__, *mut *mut __FIIterable_1_Windows__CApplicationModel__CPackage) -> i32>,
pub(crate) FindPackagesByNamePublisher: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut HSTRING__, *mut HSTRING__, *mut *mut __FIIterable_1_Windows__CApplicationModel__CPackage) -> i32>,
pub(crate) FindPackagesByUserSecurityIdNamePublisher: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut HSTRING__, *mut HSTRING__, *mut HSTRING__, *mut *mut __FIIterable_1_Windows__CApplicationModel__CPackage) -> i32>,
pub(crate) FindUsers: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut HSTRING__, *mut *mut __FIIterable_1_Windows__CManagement__CDeployment__CPackageUserInformation) -> i32>,
pub(crate) SetPackageState: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut HSTRING__, i32) -> i32>,
pub(crate) FindPackageByPackageFullName: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut HSTRING__, *mut *mut __x_ABI_CWindows_CApplicationModel_CIPackage) -> i32>,
pub(crate) CleanupPackageForUserAsync: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut HSTRING__, *mut HSTRING__, *mut *mut __FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress) -> i32>,
pub(crate) FindPackagesByPackageFamilyName: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut HSTRING__, *mut *mut __FIIterable_1_Windows__CApplicationModel__CPackage) -> i32>,
pub(crate) FindPackagesByUserSecurityIdPackageFamilyName: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut HSTRING__, *mut HSTRING__, *mut *mut __FIIterable_1_Windows__CApplicationModel__CPackage) -> i32>,
pub(crate) FindPackageByUserSecurityIdPackageFullName: Option<unsafe extern "C" fn(*mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager, *mut HSTRING__, *mut HSTRING__, *mut *mut __x_ABI_CWindows_CApplicationModel_CIPackage) -> i32>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions {
    pub(crate) lpVtbl: *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptionsVtbl,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptionsVtbl {
    pub(crate) QueryInterface: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut _GUID,
            *mut *mut c_void,
        ) -> i32,
    >,
    pub(crate) AddRef: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
        ) -> u32,
    >,
    pub(crate) Release: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
        ) -> u32,
    >,
    pub(crate) GetIids: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut u32,
            *mut *mut _GUID,
        ) -> i32,
    >,
    pub(crate) GetRuntimeClassName: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut *mut HSTRING__,
        ) -> i32,
    >,
    pub(crate) GetTrustLevel: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut i32,
        ) -> i32,
    >,
    pub(crate) get_DependencyPackageUris: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut *mut __FIVector_1_Windows__CFoundation__CUri,
        ) -> i32,
    >,
    pub(crate) get_AppDataVolume: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut *mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageVolume,
        ) -> i32,
    >,
    pub(crate) put_AppDataVolume: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIPackageVolume,
        ) -> i32,
    >,
    pub(crate) get_OptionalPackageFamilyNames: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut *mut __FIVector_1_HSTRING,
        ) -> i32,
    >,
    pub(crate) get_ExternalLocationUri: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
        ) -> i32,
    >,
    pub(crate) put_ExternalLocationUri: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut __x_ABI_CWindows_CFoundation_CIUriRuntimeClass,
        ) -> i32,
    >,
    pub(crate) get_DeveloperMode: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) put_DeveloperMode: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            u8,
        ) -> i32,
    >,
    pub(crate) get_ForceAppShutdown: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) put_ForceAppShutdown: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            u8,
        ) -> i32,
    >,
    pub(crate) get_ForceTargetAppShutdown: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) put_ForceTargetAppShutdown: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            u8,
        ) -> i32,
    >,
    pub(crate) get_ForceUpdateFromAnyVersion: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) put_ForceUpdateFromAnyVersion: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            u8,
        ) -> i32,
    >,
    pub(crate) get_InstallAllResources: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) put_InstallAllResources: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            u8,
        ) -> i32,
    >,
    pub(crate) get_StageInPlace: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) put_StageInPlace: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            u8,
        ) -> i32,
    >,
    pub(crate) get_AllowUnsigned: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) put_AllowUnsigned: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            u8,
        ) -> i32,
    >,
    pub(crate) get_DeferRegistrationWhenPackagesAreInUse: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            *mut u8,
        ) -> i32,
    >,
    pub(crate) put_DeferRegistrationWhenPackagesAreInUse: Option<
        unsafe extern "C" fn(
            *mut __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
            u8,
        ) -> i32,
    >,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct _browseinfoW {
    pub(crate) hwndOwner: *mut HWND__,
    pub(crate) pidlRoot: *mut _ITEMIDLIST,
    pub(crate) pszDisplayName: *mut u16,
    pub(crate) lpszTitle: *mut u16,
    pub(crate) ulFlags: u32,
    pub(crate) lpfn: Option<unsafe extern "C" fn(*mut HWND__, u32, isize, isize) -> i32>,
    pub(crate) lParam: isize,
    pub(crate) iImage: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagBITMAP {
    pub(crate) bmType: i32,
    pub(crate) bmWidth: i32,
    pub(crate) bmHeight: i32,
    pub(crate) bmWidthBytes: i32,
    pub(crate) bmPlanes: u16,
    pub(crate) bmBitsPixel: u16,
    pub(crate) bmBits: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagBITMAPINFO {
    pub(crate) bmiHeader: tagBITMAPINFOHEADER,
    pub(crate) bmiColors: [tagRGBQUAD; 1],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagBITMAPINFOHEADER {
    pub(crate) biSize: u32,
    pub(crate) biWidth: i32,
    pub(crate) biHeight: i32,
    pub(crate) biPlanes: u16,
    pub(crate) biBitCount: u16,
    pub(crate) biCompression: u32,
    pub(crate) biSizeImage: u32,
    pub(crate) biXPelsPerMeter: i32,
    pub(crate) biYPelsPerMeter: i32,
    pub(crate) biClrUsed: u32,
    pub(crate) biClrImportant: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagCOMBOBOXINFO {
    pub(crate) cbSize: u32,
    pub(crate) rcItem: tagRECT,
    pub(crate) rcButton: tagRECT,
    pub(crate) stateButton: u32,
    pub(crate) hwndCombo: *mut HWND__,
    pub(crate) hwndItem: *mut HWND__,
    pub(crate) hwndList: *mut HWND__,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagCREATESTRUCTW {
    pub(crate) lpCreateParams: *mut c_void,
    pub(crate) hInstance: *mut HINSTANCE__,
    pub(crate) hMenu: *mut HMENU__,
    pub(crate) hwndParent: *mut HWND__,
    pub(crate) cy: i32,
    pub(crate) cx: i32,
    pub(crate) y: i32,
    pub(crate) x: i32,
    pub(crate) style: i32,
    pub(crate) lpszName: *mut u16,
    pub(crate) lpszClass: *mut u16,
    pub(crate) dwExStyle: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagDRAWITEMSTRUCT {
    pub(crate) CtlType: u32,
    pub(crate) CtlID: u32,
    pub(crate) itemID: u32,
    pub(crate) itemAction: u32,
    pub(crate) itemState: u32,
    pub(crate) hwndItem: *mut HWND__,
    pub(crate) hDC: *mut HDC__,
    pub(crate) rcItem: tagRECT,
    pub(crate) itemData: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagFORMATETC {
    pub(crate) cfFormat: u16,
    pub(crate) ptd: *mut tagDVTARGETDEVICE,
    pub(crate) dwAspect: u32,
    pub(crate) lindex: i32,
    pub(crate) tymed: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagGCP_RESULTSW {
    pub(crate) lStructSize: u32,
    pub(crate) lpOutString: *mut u16,
    pub(crate) lpOrder: *mut u32,
    pub(crate) lpDx: *mut i32,
    pub(crate) lpCaretPos: *mut i32,
    pub(crate) lpClass: *mut i8,
    pub(crate) lpGlyphs: *mut u16,
    pub(crate) nGlyphs: u32,
    pub(crate) nMaxFit: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagINITCOMMONCONTROLSEX {
    pub(crate) dwSize: u32,
    pub(crate) dwICC: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagLVCOLUMNW {
    pub(crate) mask: u32,
    pub(crate) fmt: i32,
    pub(crate) cx: i32,
    pub(crate) pszText: *mut u16,
    pub(crate) cchTextMax: i32,
    pub(crate) iSubItem: i32,
    pub(crate) iImage: i32,
    pub(crate) iOrder: i32,
    pub(crate) cxMin: i32,
    pub(crate) cxDefault: i32,
    pub(crate) cxIdeal: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagLVITEMW {
    pub(crate) mask: u32,
    pub(crate) iItem: i32,
    pub(crate) iSubItem: i32,
    pub(crate) state: u32,
    pub(crate) stateMask: u32,
    pub(crate) pszText: *mut u16,
    pub(crate) cchTextMax: i32,
    pub(crate) iImage: i32,
    pub(crate) lParam: isize,
    pub(crate) iIndent: i32,
    pub(crate) iGroupId: i32,
    pub(crate) cColumns: u32,
    pub(crate) puColumns: *mut u32,
    pub(crate) piColFmt: *mut i32,
    pub(crate) iGroup: i32,
}
#[repr(C, packed)]
#[derive(Clone, Copy)]
pub(crate) struct tagLVKEYDOWN {
    pub(crate) hdr: tagNMHDR,
    pub(crate) wVKey: u16,
    pub(crate) flags: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagMENUITEMINFOW {
    pub(crate) cbSize: u32,
    pub(crate) fMask: u32,
    pub(crate) fType: u32,
    pub(crate) fState: u32,
    pub(crate) wID: u32,
    pub(crate) hSubMenu: *mut HMENU__,
    pub(crate) hbmpChecked: *mut HBITMAP__,
    pub(crate) hbmpUnchecked: *mut HBITMAP__,
    pub(crate) dwItemData: usize,
    pub(crate) dwTypeData: *mut u16,
    pub(crate) cch: u32,
    pub(crate) hbmpItem: *mut HBITMAP__,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagMSG {
    pub(crate) hwnd: *mut HWND__,
    pub(crate) message: u32,
    pub(crate) wParam: usize,
    pub(crate) lParam: isize,
    pub(crate) time: u32,
    pub(crate) pt: tagPOINT,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagNMCUSTOMDRAWINFO {
    pub(crate) hdr: tagNMHDR,
    pub(crate) dwDrawStage: u32,
    pub(crate) hdc: *mut HDC__,
    pub(crate) rc: tagRECT,
    pub(crate) dwItemSpec: usize,
    pub(crate) uItemState: u32,
    pub(crate) lItemlParam: isize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagNMHDR {
    pub(crate) hwndFrom: *mut HWND__,
    pub(crate) idFrom: usize,
    pub(crate) code: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagNMLISTVIEW {
    pub(crate) hdr: tagNMHDR,
    pub(crate) iItem: i32,
    pub(crate) iSubItem: i32,
    pub(crate) uNewState: u32,
    pub(crate) uOldState: u32,
    pub(crate) uChanged: u32,
    pub(crate) ptAction: tagPOINT,
    pub(crate) lParam: isize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagNMLVCUSTOMDRAW {
    pub(crate) nmcd: tagNMCUSTOMDRAWINFO,
    pub(crate) clrText: u32,
    pub(crate) clrTextBk: u32,
    pub(crate) iSubItem: i32,
    pub(crate) dwItemType: u32,
    pub(crate) clrFace: u32,
    pub(crate) iIconEffect: i32,
    pub(crate) iIconPhase: i32,
    pub(crate) iPartId: i32,
    pub(crate) iStateId: i32,
    pub(crate) rcText: tagRECT,
    pub(crate) uAlign: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagOFNW {
    pub(crate) lStructSize: u32,
    pub(crate) hwndOwner: *mut HWND__,
    pub(crate) hInstance: *mut HINSTANCE__,
    pub(crate) lpstrFilter: *mut u16,
    pub(crate) lpstrCustomFilter: *mut u16,
    pub(crate) nMaxCustFilter: u32,
    pub(crate) nFilterIndex: u32,
    pub(crate) lpstrFile: *mut u16,
    pub(crate) nMaxFile: u32,
    pub(crate) lpstrFileTitle: *mut u16,
    pub(crate) nMaxFileTitle: u32,
    pub(crate) lpstrInitialDir: *mut u16,
    pub(crate) lpstrTitle: *mut u16,
    pub(crate) Flags: u32,
    pub(crate) nFileOffset: u16,
    pub(crate) nFileExtension: u16,
    pub(crate) lpstrDefExt: *mut u16,
    pub(crate) lCustData: isize,
    pub(crate) lpfnHook: Option<unsafe extern "C" fn(*mut HWND__, u32, usize, isize) -> usize>,
    pub(crate) lpTemplateName: *mut u16,
    pub(crate) pvReserved: *mut c_void,
    pub(crate) dwReserved: u32,
    pub(crate) FlagsEx: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagPAINTSTRUCT {
    pub(crate) hdc: *mut HDC__,
    pub(crate) fErase: i32,
    pub(crate) rcPaint: tagRECT,
    pub(crate) fRestore: i32,
    pub(crate) fIncUpdate: i32,
    pub(crate) rgbReserved: [u8; 32],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagPOINT {
    pub(crate) x: i32,
    pub(crate) y: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagPROCESSENTRY32W {
    pub(crate) dwSize: u32,
    pub(crate) cntUsage: u32,
    pub(crate) th32ProcessID: u32,
    pub(crate) th32DefaultHeapID: usize,
    pub(crate) th32ModuleID: u32,
    pub(crate) cntThreads: u32,
    pub(crate) th32ParentProcessID: u32,
    pub(crate) pcPriClassBase: i32,
    pub(crate) dwFlags: u32,
    pub(crate) szExeFile: [u16; 260],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagRECT {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagRGBQUAD {
    pub(crate) rgbBlue: u8,
    pub(crate) rgbGreen: u8,
    pub(crate) rgbRed: u8,
    pub(crate) rgbReserved: u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagSIZE {
    pub(crate) cx: i32,
    pub(crate) cy: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagSTGMEDIUM {
    pub(crate) tymed: u32,
    pub(crate) anon: tagSTGMEDIUM_anon,
    pub(crate) pUnkForRelease: *mut IUnknown,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union tagSTGMEDIUM_anon {
    pub(crate) hBitmap: *mut HBITMAP__,
    pub(crate) hMetaFilePict: *mut c_void,
    pub(crate) hEnhMetaFile: *mut HENHMETAFILE__,
    pub(crate) hGlobal: *mut c_void,
    pub(crate) lpszFileName: *mut u16,
    pub(crate) pstm: *mut IStream,
    pub(crate) pstg: *mut IStorage,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagWNDCLASSEXW {
    pub(crate) cbSize: u32,
    pub(crate) style: u32,
    pub(crate) lpfnWndProc: Option<unsafe extern "C" fn(*mut HWND__, u32, usize, isize) -> isize>,
    pub(crate) cbClsExtra: i32,
    pub(crate) cbWndExtra: i32,
    pub(crate) hInstance: *mut HINSTANCE__,
    pub(crate) hIcon: *mut HICON__,
    pub(crate) hCursor: *mut HICON__,
    pub(crate) hbrBackground: *mut HBRUSH__,
    pub(crate) lpszMenuName: *mut u16,
    pub(crate) lpszClassName: *mut u16,
    pub(crate) hIconSm: *mut HICON__,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct tagWNDCLASSW {
    pub(crate) style: u32,
    pub(crate) lpfnWndProc: Option<unsafe extern "C" fn(*mut HWND__, u32, usize, isize) -> isize>,
    pub(crate) cbClsExtra: i32,
    pub(crate) cbWndExtra: i32,
    pub(crate) hInstance: *mut HINSTANCE__,
    pub(crate) hIcon: *mut HICON__,
    pub(crate) hCursor: *mut HICON__,
    pub(crate) hbrBackground: *mut HBRUSH__,
    pub(crate) lpszMenuName: *mut u16,
    pub(crate) lpszClassName: *mut u16,
}
pub(crate) const CLSCTX_INPROC_SERVER: i32 = 1;
pub(crate) const COINIT_APARTMENTTHREADED: i32 = 2;
pub(crate) const Completed: i32 = 1;
pub(crate) const DVASPECT_CONTENT: i32 = 1;
pub(crate) const ECF_DEFAULT: i32 = 0;
pub(crate) const ECF_HASSUBCOMMANDS: i32 = 1;
pub(crate) const ECF_ISSEPARATOR: i32 = 8;
pub(crate) const ECS_ENABLED: i32 = 0;
pub(crate) const ECS_HIDDEN: i32 = 2;
pub(crate) const FOS_FORCEFILESYSTEM: i32 = 64;
pub(crate) const FOS_PATHMUSTEXIST: i32 = 2048;
pub(crate) const FOS_PICKFOLDERS: i32 = 32;
pub(crate) const FileBasicInfo: i32 = 0;
pub(crate) const FindExInfoBasic: i32 = 1;
pub(crate) const FindExSearchNameMatch: i32 = 0;
pub(crate) const GetFileExInfoStandard: i32 = 0;
pub(crate) const HeapOptimizeResources: i32 = 3;
pub(crate) const RO_INIT_MULTITHREADED: i32 = 1;
pub(crate) const RemovalOptions_None: i32 = 0;
pub(crate) const SFGAO_FOLDER: u32 = 0x2000_0000;
pub(crate) const SFGAO_STREAM: u32 = 0x0040_0000;
pub(crate) const SIGDN_FILESYSPATH: i32 = -2147123200;
pub(crate) const Started: i32 = 0;
pub(crate) const TYMED_HGLOBAL: i32 = 1;

extern "C" {
    pub(crate) static mut IID_IClassFactory: _GUID;
    pub(crate) static mut IID_IContextMenu: _GUID;
    pub(crate) static mut IID_IEnumExplorerCommand: _GUID;
    pub(crate) static mut IID_IExplorerCommand: _GUID;
    pub(crate) static mut IID_IShellExtInit: _GUID;
    pub(crate) static mut IID_IUnknown: _GUID;
    pub(crate) fn AcquireSRWLockExclusive(arg0: *mut _RTL_SRWLOCK);
    pub(crate) fn AdjustWindowRectEx(arg0: *mut tagRECT, arg1: u32, arg2: i32, arg3: u32) -> i32;
    pub(crate) fn AlphaBlend(
        arg0: *mut HDC__,
        arg1: i32,
        arg2: i32,
        arg3: i32,
        arg4: i32,
        arg5: *mut HDC__,
        arg6: i32,
        arg7: i32,
        arg8: i32,
        arg9: i32,
        arg10: _BLENDFUNCTION,
    ) -> i32;
    pub(crate) fn AppendMenuW(arg0: *mut HMENU__, arg1: u32, arg2: usize, arg3: *mut u16) -> i32;
    pub(crate) fn BeginPaint(arg0: *mut HWND__, arg1: *mut tagPAINTSTRUCT) -> *mut HDC__;
    pub(crate) fn BitBlt(
        arg0: *mut HDC__,
        arg1: i32,
        arg2: i32,
        arg3: i32,
        arg4: i32,
        arg5: *mut HDC__,
        arg6: i32,
        arg7: i32,
        arg8: u32,
    ) -> i32;
    pub(crate) fn CallWindowProcW(
        arg0: Option<unsafe extern "C" fn(*mut HWND__, u32, usize, isize) -> isize>,
        arg1: *mut HWND__,
        arg2: u32,
        arg3: usize,
        arg4: isize,
    ) -> isize;
    pub(crate) fn CancelSynchronousIo(arg0: *mut c_void) -> i32;
    pub(crate) fn CertComparePublicKeyInfo(
        arg0: u32,
        arg1: *mut _CERT_PUBLIC_KEY_INFO,
        arg2: *mut _CERT_PUBLIC_KEY_INFO,
    ) -> i32;
    pub(crate) fn CertDuplicateCertificateContext(arg0: *mut _CERT_CONTEXT) -> *mut _CERT_CONTEXT;
    pub(crate) fn CertFreeCertificateContext(arg0: *mut _CERT_CONTEXT) -> i32;
    pub(crate) fn ClientToScreen(arg0: *mut HWND__, arg1: *mut tagPOINT) -> i32;
    pub(crate) fn CloseHandle(arg0: *mut c_void) -> i32;
    pub(crate) fn CoCreateInstance(
        arg0: *mut _GUID,
        arg1: *mut IUnknown,
        arg2: u32,
        arg3: *mut _GUID,
        arg4: *mut *mut c_void,
    ) -> i32;
    pub(crate) fn CoInitializeEx(arg0: *mut c_void, arg1: u32) -> i32;
    pub(crate) fn CoTaskMemFree(arg0: *mut c_void);
    pub(crate) fn CoUninitialize();
    pub(crate) fn CommandLineToArgvW(arg0: *mut u16, arg1: *mut i32) -> *mut *mut u16;
    pub(crate) fn CompareStringOrdinal(
        arg0: *mut u16,
        arg1: i32,
        arg2: *mut u16,
        arg3: i32,
        arg4: i32,
    ) -> i32;
    pub(crate) fn CreateCompatibleBitmap(arg0: *mut HDC__, arg1: i32, arg2: i32) -> *mut HBITMAP__;
    pub(crate) fn CreateCompatibleDC(arg0: *mut HDC__) -> *mut HDC__;
    pub(crate) fn CreateDIBSection(
        arg0: *mut HDC__,
        arg1: *mut tagBITMAPINFO,
        arg2: u32,
        arg3: *mut *mut c_void,
        arg4: *mut c_void,
        arg5: u32,
    ) -> *mut HBITMAP__;
    pub(crate) fn CreateDirectoryW(arg0: *mut u16, arg1: *mut _SECURITY_ATTRIBUTES) -> i32;
    pub(crate) fn CreateEventW(
        arg0: *mut _SECURITY_ATTRIBUTES,
        arg1: i32,
        arg2: i32,
        arg3: *mut u16,
    ) -> *mut c_void;
    pub(crate) fn CreateFileMappingW(
        arg0: *mut c_void,
        arg1: *mut _SECURITY_ATTRIBUTES,
        arg2: u32,
        arg3: u32,
        arg4: u32,
        arg5: *mut u16,
    ) -> *mut c_void;
    pub(crate) fn CreateFileW(
        arg0: *mut u16,
        arg1: u32,
        arg2: u32,
        arg3: *mut _SECURITY_ATTRIBUTES,
        arg4: u32,
        arg5: u32,
        arg6: *mut c_void,
    ) -> *mut c_void;
    pub(crate) fn CreateFontW(
        arg0: i32,
        arg1: i32,
        arg2: i32,
        arg3: i32,
        arg4: i32,
        arg5: u32,
        arg6: u32,
        arg7: u32,
        arg8: u32,
        arg9: u32,
        arg10: u32,
        arg11: u32,
        arg12: u32,
        arg13: *mut u16,
    ) -> *mut HFONT__;
    pub(crate) fn CreatePen(arg0: i32, arg1: i32, arg2: u32) -> *mut HPEN__;
    pub(crate) fn CreatePopupMenu() -> *mut HMENU__;
    pub(crate) fn CreateProcessA(
        arg0: *mut i8,
        arg1: *mut i8,
        arg2: *mut _SECURITY_ATTRIBUTES,
        arg3: *mut _SECURITY_ATTRIBUTES,
        arg4: i32,
        arg5: u32,
        arg6: *mut c_void,
        arg7: *mut i8,
        arg8: *mut _STARTUPINFOA,
        arg9: *mut _PROCESS_INFORMATION,
    ) -> i32;
    pub(crate) fn CreateProcessW(
        arg0: *mut u16,
        arg1: *mut u16,
        arg2: *mut _SECURITY_ATTRIBUTES,
        arg3: *mut _SECURITY_ATTRIBUTES,
        arg4: i32,
        arg5: u32,
        arg6: *mut c_void,
        arg7: *mut u16,
        arg8: *mut _STARTUPINFOW,
        arg9: *mut _PROCESS_INFORMATION,
    ) -> i32;
    pub(crate) fn CreateSolidBrush(arg0: u32) -> *mut HBRUSH__;
    pub(crate) fn CreateThread(
        arg0: *mut _SECURITY_ATTRIBUTES,
        arg1: usize,
        arg2: Option<unsafe extern "C" fn(*mut c_void) -> u32>,
        arg3: *mut c_void,
        arg4: u32,
        arg5: *mut u32,
    ) -> *mut c_void;
    pub(crate) fn CreateToolhelp32Snapshot(arg0: u32, arg1: u32) -> *mut c_void;
    pub(crate) fn CreateWaitableTimerExW(
        arg0: *mut _SECURITY_ATTRIBUTES,
        arg1: *mut u16,
        arg2: u32,
        arg3: u32,
    ) -> *mut c_void;
    pub(crate) fn CreateWindowExW(
        arg0: u32,
        arg1: *mut u16,
        arg2: *mut u16,
        arg3: u32,
        arg4: i32,
        arg5: i32,
        arg6: i32,
        arg7: i32,
        arg8: *mut HWND__,
        arg9: *mut HMENU__,
        arg10: *mut HINSTANCE__,
        arg11: *mut c_void,
    ) -> *mut HWND__;
    pub(crate) fn DefWindowProcW(arg0: *mut HWND__, arg1: u32, arg2: usize, arg3: isize) -> isize;
    pub(crate) fn DeleteCriticalSection(arg0: *mut _RTL_CRITICAL_SECTION);
    pub(crate) fn DeleteDC(arg0: *mut HDC__) -> i32;
    pub(crate) fn DeleteFileW(arg0: *mut u16) -> i32;
    pub(crate) fn DeleteObject(arg0: *mut c_void) -> i32;
    pub(crate) fn DeleteProcThreadAttributeList(arg0: *mut c_void);
    pub(crate) fn DestroyIcon(arg0: *mut HICON__) -> i32;
    pub(crate) fn DestroyMenu(arg0: *mut HMENU__) -> i32;
    pub(crate) fn DestroyWindow(arg0: *mut HWND__) -> i32;
    pub(crate) fn DisableThreadLibraryCalls(arg0: *mut HINSTANCE__) -> i32;
    pub(crate) fn DispatchMessageW(arg0: *mut tagMSG) -> isize;
    pub(crate) fn DragAcceptFiles(arg0: *mut HWND__, arg1: i32);
    pub(crate) fn DragFinish(arg0: *mut HDROP__);
    pub(crate) fn DragQueryFileW(arg0: *mut HDROP__, arg1: u32, arg2: *mut u16, arg3: u32) -> u32;
    pub(crate) fn DrawFocusRect(arg0: *mut HDC__, arg1: *mut tagRECT) -> i32;
    pub(crate) fn DrawIconEx(
        arg0: *mut HDC__,
        arg1: i32,
        arg2: i32,
        arg3: *mut HICON__,
        arg4: i32,
        arg5: i32,
        arg6: u32,
        arg7: *mut HBRUSH__,
        arg8: u32,
    ) -> i32;
    pub(crate) fn DrawTextW(
        arg0: *mut HDC__,
        arg1: *mut u16,
        arg2: i32,
        arg3: *mut tagRECT,
        arg4: u32,
    ) -> i32;
    pub(crate) fn EnableWindow(arg0: *mut HWND__, arg1: i32) -> i32;
    pub(crate) fn EndPaint(arg0: *mut HWND__, arg1: *mut tagPAINTSTRUCT) -> i32;
    pub(crate) fn EnterCriticalSection(arg0: *mut _RTL_CRITICAL_SECTION);
    pub(crate) fn ExtTextOutW(
        arg0: *mut HDC__,
        arg1: i32,
        arg2: i32,
        arg3: u32,
        arg4: *mut tagRECT,
        arg5: *mut u16,
        arg6: u32,
        arg7: *mut i32,
    ) -> i32;
    pub(crate) fn FileTimeToDosDateTime(
        arg0: *mut _FILETIME,
        arg1: *mut u16,
        arg2: *mut u16,
    ) -> i32;
    pub(crate) fn FileTimeToLocalFileTime(arg0: *mut _FILETIME, arg1: *mut _FILETIME) -> i32;
    pub(crate) fn FillRect(arg0: *mut HDC__, arg1: *mut tagRECT, arg2: *mut HBRUSH__) -> i32;
    pub(crate) fn FindClose(arg0: *mut c_void) -> i32;
    pub(crate) fn FindFirstFileA(arg0: *mut i8, arg1: *mut _WIN32_FIND_DATAA) -> *mut c_void;
    pub(crate) fn FindFirstFileExW(
        arg0: *mut u16,
        arg1: i32,
        arg2: *mut c_void,
        arg3: i32,
        arg4: *mut c_void,
        arg5: u32,
    ) -> *mut c_void;
    pub(crate) fn FindFirstFileW(arg0: *mut u16, arg1: *mut _WIN32_FIND_DATAW) -> *mut c_void;
    pub(crate) fn FindNextFileA(arg0: *mut c_void, arg1: *mut _WIN32_FIND_DATAA) -> i32;
    pub(crate) fn FindNextFileW(arg0: *mut c_void, arg1: *mut _WIN32_FIND_DATAW) -> i32;
    pub(crate) fn FormatMessageW(
        arg0: u32,
        arg1: *mut c_void,
        arg2: u32,
        arg3: u32,
        arg4: *mut u16,
        arg5: u32,
        arg6: *mut *mut i8,
    ) -> u32;
    pub(crate) fn FreeConsole() -> i32;
    pub(crate) fn FreeLibrary(arg0: *mut HINSTANCE__) -> i32;
    pub(crate) fn GetStartupInfoW(info: *mut _STARTUPINFOW);
    pub(crate) fn GetCharacterPlacementW(
        arg0: *mut HDC__,
        arg1: *mut u16,
        arg2: i32,
        arg3: i32,
        arg4: *mut tagGCP_RESULTSW,
        arg5: u32,
    ) -> u32;
    pub(crate) fn GetClassNameW(arg0: *mut HWND__, arg1: *mut u16, arg2: i32) -> i32;
    pub(crate) fn GetClientRect(arg0: *mut HWND__, arg1: *mut tagRECT) -> i32;
    pub(crate) fn GetClipBox(arg0: *mut HDC__, arg1: *mut tagRECT) -> i32;
    pub(crate) fn GetComboBoxInfo(arg0: *mut HWND__, arg1: *mut tagCOMBOBOXINFO) -> i32;
    pub(crate) fn GetCommandLineW() -> *mut u16;
    pub(crate) fn GetCurrentDirectoryA(arg0: u32, arg1: *mut i8) -> u32;
    pub(crate) fn GetCurrentProcess() -> *mut c_void;
    pub(crate) fn GetCurrentProcessId() -> u32;
    pub(crate) fn GetCursorPos(arg0: *mut tagPOINT) -> i32;
    pub(crate) fn GetDC(arg0: *mut HWND__) -> *mut HDC__;
    pub(crate) fn GetDIBits(
        arg0: *mut HDC__,
        arg1: *mut HBITMAP__,
        arg2: u32,
        arg3: u32,
        arg4: *mut c_void,
        arg5: *mut tagBITMAPINFO,
        arg6: u32,
    ) -> i32;
    pub(crate) fn GetDlgCtrlID(arg0: *mut HWND__) -> i32;
    pub(crate) fn GetDlgItem(arg0: *mut HWND__, arg1: i32) -> *mut HWND__;
    pub(crate) fn GetDriveTypeW(arg0: *mut u16) -> u32;
    pub(crate) fn GetEnvironmentVariableA(arg0: *mut i8, arg1: *mut i8, arg2: u32) -> u32;
    pub(crate) fn GetEnvironmentVariableW(arg0: *mut u16, arg1: *mut u16, arg2: u32) -> u32;
    pub(crate) fn GetFileAttributesA(arg0: *mut i8) -> u32;
    pub(crate) fn GetFileAttributesExA(arg0: *mut i8, arg1: i32, arg2: *mut c_void) -> i32;
    pub(crate) fn GetFileAttributesExW(arg0: *mut u16, arg1: i32, arg2: *mut c_void) -> i32;
    pub(crate) fn GetFileAttributesW(arg0: *mut u16) -> u32;
    pub(crate) fn GetFileInformationByHandle(
        arg0: *mut c_void,
        arg1: *mut _BY_HANDLE_FILE_INFORMATION,
    ) -> i32;
    pub(crate) fn GetFileInformationByHandleEx(
        arg0: *mut c_void,
        arg1: i32,
        arg2: *mut c_void,
        arg3: u32,
    ) -> i32;
    pub(crate) fn GetFinalPathNameByHandleW(
        file: *mut c_void,
        path: *mut u16,
        size: u32,
        flags: u32,
    ) -> u32;
    pub(crate) fn GetFocus() -> *mut HWND__;
    pub(crate) fn GetExitCodeThread(arg0: *mut c_void, arg1: *mut u32) -> i32;
    pub(crate) fn GetFullPathNameW(
        arg0: *mut u16,
        arg1: u32,
        arg2: *mut u16,
        arg3: *mut *mut u16,
    ) -> u32;
    pub(crate) fn GetIconInfo(arg0: *mut HICON__, arg1: *mut _ICONINFO) -> i32;
    pub(crate) fn GetKeyState(arg0: i32) -> i16;
    pub(crate) fn GetLastError() -> u32;
    pub(crate) fn GetLogicalDrives() -> u32;
    pub(crate) fn GetMenuItemCount(arg0: *mut HMENU__) -> i32;
    pub(crate) fn GetMenuItemInfoW(
        arg0: *mut HMENU__,
        arg1: u32,
        arg2: i32,
        arg3: *mut tagMENUITEMINFOW,
    ) -> i32;
    pub(crate) fn GetMessageW(arg0: *mut tagMSG, arg1: *mut HWND__, arg2: u32, arg3: u32) -> i32;
    pub(crate) fn GetModuleFileNameA(arg0: *mut HINSTANCE__, arg1: *mut i8, arg2: u32) -> u32;
    pub(crate) fn GetModuleFileNameW(arg0: *mut HINSTANCE__, arg1: *mut u16, arg2: u32) -> u32;
    pub(crate) fn GetModuleHandleW(arg0: *mut u16) -> *mut HINSTANCE__;
    pub(crate) fn GetObjectW(arg0: *mut c_void, arg1: i32, arg2: *mut c_void) -> i32;
    pub(crate) fn GetOpenFileNameW(arg0: *mut tagOFNW) -> i32;
    pub(crate) fn GetOverlappedResult(
        arg0: *mut c_void,
        arg1: *mut _OVERLAPPED,
        arg2: *mut u32,
        arg3: i32,
    ) -> i32;
    pub(crate) fn GetProcAddress(
        arg0: *mut HINSTANCE__,
        arg1: *mut i8,
    ) -> Option<unsafe extern "C" fn() -> isize>;
    pub(crate) fn GetProcessHeap() -> *mut c_void;
    pub(crate) fn GetSaveFileNameW(arg0: *mut tagOFNW) -> i32;
    pub(crate) fn GetStockObject(arg0: i32) -> *mut c_void;
    pub(crate) fn GetSystemInfo(arg0: *mut _SYSTEM_INFO);
    pub(crate) fn GetSystemMetrics(arg0: i32) -> i32;
    pub(crate) fn GetSystemTimeAsFileTime(time: *mut _FILETIME);
    pub(crate) fn GetSystemWindowsDirectoryA(arg0: *mut i8, arg1: u32) -> u32;
    pub(crate) fn GetTempPathW(arg0: u32, arg1: *mut u16) -> u32;
    pub(crate) fn GetTextExtentPoint32W(
        arg0: *mut HDC__,
        arg1: *mut u16,
        arg2: i32,
        arg3: *mut tagSIZE,
    ) -> i32;
    pub(crate) fn GetTickCount64() -> u64;
    pub(crate) fn GetVolumeInformationByHandleW(
        arg0: *mut c_void,
        arg1: *mut u16,
        arg2: u32,
        arg3: *mut u32,
        arg4: *mut u32,
        arg5: *mut u32,
        arg6: *mut u16,
        arg7: u32,
    ) -> i32;
    pub(crate) fn GetWindowLongPtrW(arg0: *mut HWND__, arg1: i32) -> isize;
    pub(crate) fn GetWindowRect(arg0: *mut HWND__, arg1: *mut tagRECT) -> i32;
    pub(crate) fn GetWindowTextLengthW(arg0: *mut HWND__) -> i32;
    pub(crate) fn GetWindowTextW(arg0: *mut HWND__, arg1: *mut u16, arg2: i32) -> i32;
    pub(crate) fn GlobalLock(arg0: *mut c_void) -> *mut c_void;
    pub(crate) fn GlobalMemoryStatusEx(arg0: *mut _MEMORYSTATUSEX) -> i32;
    pub(crate) fn GlobalSize(arg0: *mut c_void) -> usize;
    pub(crate) fn GlobalUnlock(arg0: *mut c_void) -> i32;
    pub(crate) fn HeapSetInformation(
        arg0: *mut c_void,
        arg1: i32,
        arg2: *mut c_void,
        arg3: usize,
    ) -> i32;
    pub(crate) fn ILCreateFromPathW(arg0: *mut u16) -> *mut _ITEMIDLIST;
    pub(crate) fn ILFree(arg0: *mut _ITEMIDLIST);
    pub(crate) fn InitCommonControlsEx(arg0: *mut tagINITCOMMONCONTROLSEX) -> i32;
    pub(crate) fn InitializeConditionVariable(arg0: *mut _RTL_CONDITION_VARIABLE);
    pub(crate) fn InitializeCriticalSection(arg0: *mut _RTL_CRITICAL_SECTION);
    pub(crate) fn InitializeProcThreadAttributeList(
        arg0: *mut c_void,
        arg1: u32,
        arg2: u32,
        arg3: *mut usize,
    ) -> i32;
    pub(crate) fn InsertMenuItemW(
        arg0: *mut HMENU__,
        arg1: u32,
        arg2: i32,
        arg3: *mut tagMENUITEMINFOW,
    ) -> i32;
    pub(crate) fn IntersectRect(arg0: *mut tagRECT, arg1: *mut tagRECT, arg2: *mut tagRECT) -> i32;
    pub(crate) fn InvalidateRect(arg0: *mut HWND__, arg1: *mut tagRECT, arg2: i32) -> i32;
    pub(crate) fn IsDialogMessageW(arg0: *mut HWND__, arg1: *mut tagMSG) -> i32;
    pub(crate) fn IsRectEmpty(arg0: *mut tagRECT) -> i32;
    pub(crate) fn IsWindow(arg0: *mut HWND__) -> i32;
    pub(crate) fn IsWindowEnabled(arg0: *mut HWND__) -> i32;
    pub(crate) fn IsWindowVisible(arg0: *mut HWND__) -> i32;
    pub(crate) fn KillTimer(arg0: *mut HWND__, arg1: usize) -> i32;
    pub(crate) fn LeaveCriticalSection(arg0: *mut _RTL_CRITICAL_SECTION);
    pub(crate) fn LineTo(arg0: *mut HDC__, arg1: i32, arg2: i32) -> i32;
    pub(crate) fn LoadCursorW(arg0: *mut HINSTANCE__, arg1: *mut u16) -> *mut HICON__;
    pub(crate) fn LoadImageW(
        arg0: *mut HINSTANCE__,
        arg1: *mut u16,
        arg2: u32,
        arg3: i32,
        arg4: i32,
        arg5: u32,
    ) -> *mut c_void;
    pub(crate) fn LoadLibraryExW(arg0: *mut u16, arg1: *mut c_void, arg2: u32) -> *mut HINSTANCE__;
    pub(crate) fn LocalFree(arg0: *mut c_void) -> *mut c_void;
    pub(crate) fn MapViewOfFile(
        arg0: *mut c_void,
        arg1: u32,
        arg2: u32,
        arg3: u32,
        arg4: usize,
    ) -> *mut c_void;
    pub(crate) fn MessageBoxW(arg0: *mut HWND__, arg1: *mut u16, arg2: *mut u16, arg3: u32) -> i32;
    pub(crate) fn MoveFileExW(arg0: *mut u16, arg1: *mut u16, arg2: u32) -> i32;
    pub(crate) fn SetFileInformationByHandle(
        file: *mut c_void,
        class: i32,
        info: *mut c_void,
        size: u32,
    ) -> i32;
    pub(crate) fn MoveToEx(arg0: *mut HDC__, arg1: i32, arg2: i32, arg3: *mut tagPOINT) -> i32;
    pub(crate) fn MoveWindow(
        arg0: *mut HWND__,
        arg1: i32,
        arg2: i32,
        arg3: i32,
        arg4: i32,
        arg5: i32,
    ) -> i32;
    pub(crate) fn MsgWaitForMultipleObjectsEx(
        arg0: u32,
        arg1: *mut *mut c_void,
        arg2: u32,
        arg3: u32,
        arg4: u32,
    ) -> u32;
    pub(crate) fn MulDiv(arg0: i32, arg1: i32, arg2: i32) -> i32;
    pub(crate) fn MultiByteToWideChar(
        arg0: u32,
        arg1: u32,
        arg2: *mut i8,
        arg3: i32,
        arg4: *mut u16,
        arg5: i32,
    ) -> i32;
    pub(crate) fn OpenProcess(arg0: u32, arg1: i32, arg2: u32) -> *mut c_void;
    pub(crate) fn PeekMessageW(
        arg0: *mut tagMSG,
        arg1: *mut HWND__,
        arg2: u32,
        arg3: u32,
        arg4: u32,
    ) -> i32;
    pub(crate) fn PostMessageW(arg0: *mut HWND__, arg1: u32, arg2: usize, arg3: isize) -> i32;
    pub(crate) fn PostQuitMessage(arg0: i32);
    pub(crate) fn Process32FirstW(arg0: *mut c_void, arg1: *mut tagPROCESSENTRY32W) -> i32;
    pub(crate) fn Process32NextW(arg0: *mut c_void, arg1: *mut tagPROCESSENTRY32W) -> i32;
    pub(crate) fn PtInRect(arg0: *mut tagRECT, arg1: tagPOINT) -> i32;
    pub(crate) fn QueryDosDeviceW(drive: *mut u16, target: *mut u16, cap: u32) -> u32;
    pub(crate) fn QueryPerformanceCounter(arg0: *mut _LARGE_INTEGER) -> i32;
    pub(crate) fn QueryPerformanceFrequency(arg0: *mut _LARGE_INTEGER) -> i32;
    pub(crate) fn ReOpenFile(arg0: *mut c_void, arg1: u32, arg2: u32, arg3: u32) -> *mut c_void;
    pub(crate) fn ReadFile(
        arg0: *mut c_void,
        arg1: *mut c_void,
        arg2: u32,
        arg3: *mut u32,
        arg4: *mut _OVERLAPPED,
    ) -> i32;
    pub(crate) fn RectVisible(arg0: *mut HDC__, arg1: *mut tagRECT) -> i32;
    pub(crate) fn RedrawWindow(
        arg0: *mut HWND__,
        arg1: *mut tagRECT,
        arg2: *mut HRGN__,
        arg3: u32,
    ) -> i32;
    pub(crate) fn RegCloseKey(arg0: *mut HKEY__) -> i32;
    pub(crate) fn RegCreateKeyExW(
        arg0: *mut HKEY__,
        arg1: *mut u16,
        arg2: u32,
        arg3: *mut u16,
        arg4: u32,
        arg5: u32,
        arg6: *mut _SECURITY_ATTRIBUTES,
        arg7: *mut *mut HKEY__,
        arg8: *mut u32,
    ) -> i32;
    pub(crate) fn RegDeleteKeyW(arg0: *mut HKEY__, arg1: *mut u16) -> i32;
    pub(crate) fn RegDeleteTreeW(arg0: *mut HKEY__, arg1: *mut u16) -> i32;
    pub(crate) fn RegDeleteValueW(arg0: *mut HKEY__, arg1: *mut u16) -> i32;
    pub(crate) fn RegEnumKeyExW(
        arg0: *mut HKEY__,
        arg1: u32,
        arg2: *mut u16,
        arg3: *mut u32,
        arg4: *mut u32,
        arg5: *mut u16,
        arg6: *mut u32,
        arg7: *mut _FILETIME,
    ) -> i32;
    pub(crate) fn RegOpenKeyExW(
        arg0: *mut HKEY__,
        arg1: *mut u16,
        arg2: u32,
        arg3: u32,
        arg4: *mut *mut HKEY__,
    ) -> i32;
    pub(crate) fn RegQueryInfoKeyW(
        arg0: *mut HKEY__,
        arg1: *mut u16,
        arg2: *mut u32,
        arg3: *mut u32,
        arg4: *mut u32,
        arg5: *mut u32,
        arg6: *mut u32,
        arg7: *mut u32,
        arg8: *mut u32,
        arg9: *mut u32,
        arg10: *mut u32,
        arg11: *mut _FILETIME,
    ) -> i32;
    pub(crate) fn RegQueryValueExW(
        arg0: *mut HKEY__,
        arg1: *mut u16,
        arg2: *mut u32,
        arg3: *mut u32,
        arg4: *mut u8,
        arg5: *mut u32,
    ) -> i32;
    pub(crate) fn RegSetValueExW(
        arg0: *mut HKEY__,
        arg1: *mut u16,
        arg2: u32,
        arg3: u32,
        arg4: *mut u8,
        arg5: u32,
    ) -> i32;
    pub(crate) fn RegisterClassExW(arg0: *mut tagWNDCLASSEXW) -> u16;
    pub(crate) fn RegisterClassW(arg0: *mut tagWNDCLASSW) -> u16;
    pub(crate) fn ReleaseDC(arg0: *mut HWND__, arg1: *mut HDC__) -> i32;
    pub(crate) fn ReleaseSRWLockExclusive(arg0: *mut _RTL_SRWLOCK);
    pub(crate) fn ReleaseStgMedium(arg0: *mut tagSTGMEDIUM);
    pub(crate) fn RemoveDirectoryW(arg0: *mut u16) -> i32;
    pub(crate) fn RoundRect(
        arg0: *mut HDC__,
        arg1: i32,
        arg2: i32,
        arg3: i32,
        arg4: i32,
        arg5: i32,
        arg6: i32,
    ) -> i32;
    pub(crate) fn SHBrowseForFolderW(arg0: *mut _browseinfoW) -> *mut _ITEMIDLIST;
    pub(crate) fn SHChangeNotify(arg0: i32, arg1: u32, arg2: *mut c_void, arg3: *mut c_void);
    pub(crate) fn SHGetPathFromIDListW(arg0: *mut _ITEMIDLIST, arg1: *mut u16) -> i32;
    pub(crate) fn SHStrDupW(arg0: *mut u16, arg1: *mut *mut u16) -> i32;
    pub(crate) fn SelectObject(arg0: *mut HDC__, arg1: *mut c_void) -> *mut c_void;
    pub(crate) fn SendMessageW(arg0: *mut HWND__, arg1: u32, arg2: usize, arg3: isize) -> isize;
    pub(crate) fn SetBkColor(arg0: *mut HDC__, arg1: u32) -> u32;
    pub(crate) fn SetBkMode(arg0: *mut HDC__, arg1: i32) -> i32;
    pub(crate) fn SetDefaultDllDirectories(arg0: u32) -> i32;
    pub(crate) fn SetEvent(arg0: *mut c_void) -> i32;
    pub(crate) fn SetEndOfFile(file: *mut c_void) -> i32;
    pub(crate) fn SetFilePointerEx(
        file: *mut c_void,
        distance: i64,
        position: *mut i64,
        method: u32,
    ) -> i32;
    pub(crate) fn SetFocus(arg0: *mut HWND__) -> *mut HWND__;
    pub(crate) fn SetHandleInformation(arg0: *mut c_void, arg1: u32, arg2: u32) -> i32;
    pub(crate) fn SetForegroundWindow(arg0: *mut HWND__) -> i32;
    pub(crate) fn SetLastError(code: u32);
    pub(crate) fn SetMenuItemInfoW(
        arg0: *mut HMENU__,
        arg1: u32,
        arg2: i32,
        arg3: *mut tagMENUITEMINFOW,
    ) -> i32;
    pub(crate) fn SetRect(arg0: *mut tagRECT, arg1: i32, arg2: i32, arg3: i32, arg4: i32) -> i32;
    pub(crate) fn SetRectEmpty(arg0: *mut tagRECT) -> i32;
    pub(crate) fn SetTextColor(arg0: *mut HDC__, arg1: u32) -> u32;
    pub(crate) fn SetWaitableTimer(
        arg0: *mut c_void,
        arg1: *mut _LARGE_INTEGER,
        arg2: i32,
        arg3: Option<unsafe extern "C" fn(*mut c_void, u32, u32)>,
        arg4: *mut c_void,
        arg5: i32,
    ) -> i32;
    pub(crate) fn SetTimer(
        arg0: *mut HWND__,
        arg1: usize,
        arg2: u32,
        arg3: Option<unsafe extern "C" fn(*mut HWND__, u32, usize, u32)>,
    ) -> usize;
    pub(crate) fn SetViewportOrgEx(
        arg0: *mut HDC__,
        arg1: i32,
        arg2: i32,
        arg3: *mut tagPOINT,
    ) -> i32;
    pub(crate) fn SetWindowLongPtrW(arg0: *mut HWND__, arg1: i32, arg2: isize) -> isize;
    pub(crate) fn SetWindowPos(
        arg0: *mut HWND__,
        arg1: *mut HWND__,
        arg2: i32,
        arg3: i32,
        arg4: i32,
        arg5: i32,
        arg6: u32,
    ) -> i32;
    pub(crate) fn SetWindowTextW(arg0: *mut HWND__, arg1: *mut u16) -> i32;
    pub(crate) fn ShellExecuteA(
        arg0: *mut HWND__,
        arg1: *mut i8,
        arg2: *mut i8,
        arg3: *mut i8,
        arg4: *mut i8,
        arg5: i32,
    ) -> *mut HINSTANCE__;
    pub(crate) fn ShellExecuteExW(arg0: *mut _SHELLEXECUTEINFOW) -> i32;
    pub(crate) fn ShellExecuteW(
        arg0: *mut HWND__,
        arg1: *mut u16,
        arg2: *mut u16,
        arg3: *mut u16,
        arg4: *mut u16,
        arg5: i32,
    ) -> *mut HINSTANCE__;
    pub(crate) fn ShowWindow(arg0: *mut HWND__, arg1: i32) -> i32;
    pub(crate) fn Sleep(arg0: u32);
    pub(crate) fn SleepConditionVariableCS(
        arg0: *mut _RTL_CONDITION_VARIABLE,
        arg1: *mut _RTL_CRITICAL_SECTION,
        arg2: u32,
    ) -> i32;
    pub(crate) fn SystemParametersInfoW(arg0: u32, arg1: u32, arg2: *mut c_void, arg3: u32) -> i32;
    pub(crate) fn TerminateProcess(arg0: *mut c_void, arg1: u32) -> i32;
    pub(crate) fn TrackPopupMenuEx(
        arg0: *mut HMENU__,
        arg1: u32,
        arg2: i32,
        arg3: i32,
        arg4: *mut HWND__,
        arg5: *mut tagTPMPARAMS,
    ) -> i32;
    pub(crate) fn TranslateMessage(arg0: *mut tagMSG) -> i32;
    pub(crate) fn TryAcquireSRWLockExclusive(arg0: *mut _RTL_SRWLOCK) -> u8;
    pub(crate) fn UnmapViewOfFile(arg0: *mut c_void) -> i32;
    pub(crate) fn UpdateProcThreadAttribute(
        arg0: *mut c_void,
        arg1: u32,
        arg2: usize,
        arg3: *mut c_void,
        arg4: usize,
        arg5: *mut c_void,
        arg6: *mut usize,
    ) -> i32;
    pub(crate) fn UpdateWindow(arg0: *mut HWND__) -> i32;
    pub(crate) fn VirtualQuery(
        arg0: *mut c_void,
        arg1: *mut _MEMORY_BASIC_INFORMATION,
        arg2: usize,
    ) -> usize;
    pub(crate) fn WTHelperGetProvSignerFromChain(
        arg0: *mut _CRYPT_PROVIDER_DATA,
        arg1: u32,
        arg2: i32,
        arg3: u32,
    ) -> *mut _CRYPT_PROVIDER_SGNR;
    pub(crate) fn WTHelperProvDataFromStateData(arg0: *mut c_void) -> *mut _CRYPT_PROVIDER_DATA;
    pub(crate) fn WaitForMultipleObjects(
        arg0: u32,
        arg1: *mut *mut c_void,
        arg2: i32,
        arg3: u32,
    ) -> u32;
    pub(crate) fn WaitForSingleObject(arg0: *mut c_void, arg1: u32) -> u32;
    pub(crate) fn WakeAllConditionVariable(arg0: *mut _RTL_CONDITION_VARIABLE);
    pub(crate) fn WakeConditionVariable(arg0: *mut _RTL_CONDITION_VARIABLE);
    pub(crate) fn WideCharToMultiByte(
        arg0: u32,
        arg1: u32,
        arg2: *mut u16,
        arg3: i32,
        arg4: *mut i8,
        arg5: i32,
        arg6: *mut i8,
        arg7: *mut i32,
    ) -> i32;
    pub(crate) fn WinHttpAddRequestHeaders(
        arg0: *mut c_void,
        arg1: *mut u16,
        arg2: u32,
        arg3: u32,
    ) -> i32;
    pub(crate) fn WinHttpCloseHandle(arg0: *mut c_void) -> i32;
    pub(crate) fn WinHttpConnect(
        arg0: *mut c_void,
        arg1: *mut u16,
        arg2: u16,
        arg3: u32,
    ) -> *mut c_void;
    pub(crate) fn WinHttpCrackUrl(
        arg0: *mut u16,
        arg1: u32,
        arg2: u32,
        arg3: *mut _WINHTTP_URL_COMPONENTS,
    ) -> i32;
    pub(crate) fn WinHttpOpen(
        arg0: *mut u16,
        arg1: u32,
        arg2: *mut u16,
        arg3: *mut u16,
        arg4: u32,
    ) -> *mut c_void;
    pub(crate) fn WinHttpOpenRequest(
        arg0: *mut c_void,
        arg1: *mut u16,
        arg2: *mut u16,
        arg3: *mut u16,
        arg4: *mut u16,
        arg5: *mut *mut u16,
        arg6: u32,
    ) -> *mut c_void;
    pub(crate) fn WinHttpQueryDataAvailable(arg0: *mut c_void, arg1: *mut u32) -> i32;
    pub(crate) fn WinHttpQueryHeaders(
        arg0: *mut c_void,
        arg1: u32,
        arg2: *mut u16,
        arg3: *mut c_void,
        arg4: *mut u32,
        arg5: *mut u32,
    ) -> i32;
    pub(crate) fn WinHttpReadData(
        arg0: *mut c_void,
        arg1: *mut c_void,
        arg2: u32,
        arg3: *mut u32,
    ) -> i32;
    pub(crate) fn WinHttpReceiveResponse(arg0: *mut c_void, arg1: *mut c_void) -> i32;
    pub(crate) fn WinHttpSendRequest(
        arg0: *mut c_void,
        arg1: *mut u16,
        arg2: u32,
        arg3: *mut c_void,
        arg4: u32,
        arg5: u32,
        arg6: usize,
    ) -> i32;
    pub(crate) fn WinHttpSetOption(
        arg0: *mut c_void,
        arg1: u32,
        arg2: *mut c_void,
        arg3: u32,
    ) -> i32;
    pub(crate) fn WinHttpSetTimeouts(
        arg0: *mut c_void,
        arg1: i32,
        arg2: i32,
        arg3: i32,
        arg4: i32,
    ) -> i32;
    pub(crate) fn WinVerifyTrust(arg0: *mut HWND__, arg1: *mut _GUID, arg2: *mut c_void) -> i32;
    pub(crate) fn WriteFile(
        arg0: *mut c_void,
        arg1: *mut c_void,
        arg2: u32,
        arg3: *mut u32,
        arg4: *mut _OVERLAPPED,
    ) -> i32;
    pub(crate) fn __acrt_iob_func(arg0: u32) -> *mut _iobuf;
    pub(crate) fn _close(arg0: i32) -> i32;
    pub(crate) fn _errno() -> *mut i32;
    pub(crate) fn _fdopen(arg0: i32, arg1: *mut i8) -> *mut _iobuf;
    pub(crate) fn _fileno(arg0: *mut _iobuf) -> i32;
    pub(crate) fn _fread_nolock(
        arg0: *mut c_void,
        arg1: usize,
        arg2: usize,
        arg3: *mut _iobuf,
    ) -> usize;
    pub(crate) fn _fseeki64(arg0: *mut _iobuf, arg1: i64, arg2: i32) -> i32;
    pub(crate) fn _fseeki64_nolock(arg0: *mut _iobuf, arg1: i64, arg2: i32) -> i32;
    pub(crate) fn _ftelli64(arg0: *mut _iobuf) -> i64;
    pub(crate) fn _get_osfhandle(arg0: i32) -> isize;
    pub(crate) fn _isatty(arg0: i32) -> i32;
    pub(crate) fn _lock_file(arg0: *mut _iobuf);
    pub(crate) fn _open_osfhandle(arg0: isize, arg1: i32) -> i32;
    pub(crate) fn _strdup(arg0: *mut i8) -> *mut i8;
    pub(crate) fn _stricmp(arg0: *mut i8, arg1: *mut i8) -> i32;
    pub(crate) fn _strnicmp(arg0: *mut i8, arg1: *mut i8, arg2: usize) -> i32;
    pub(crate) fn _unlock_file(arg0: *mut _iobuf);
    pub(crate) fn _wcsicmp(arg0: *mut u16, arg1: *mut u16) -> i32;
    pub(crate) fn _wcsnicmp(arg0: *mut u16, arg1: *mut u16, arg2: usize) -> i32;
    pub(crate) fn _wfopen(arg0: *mut u16, arg1: *mut u16) -> *mut _iobuf;
    pub(crate) fn towlower(arg0: u16) -> u16;
    pub(crate) fn wcscat(arg0: *mut u16, arg1: *mut u16) -> *mut u16;
    pub(crate) fn wcscmp(arg0: *mut u16, arg1: *mut u16) -> i32;
    pub(crate) fn wcscpy(arg0: *mut u16, arg1: *mut u16) -> *mut u16;
    pub(crate) fn wcslen(arg0: *mut u16) -> usize;
    pub(crate) fn wcsncpy(arg0: *mut u16, arg1: *mut u16, arg2: usize) -> *mut u16;
    pub(crate) fn wcsrchr(arg0: *mut u16, arg1: u16) -> *mut u16;
}

// Sizes, alignments and selected offsets from the x64 headers.
native_layout!(IAsyncInfo, 8, 8);
native_layout!(IAsyncInfoVtbl, 88, 8, Close = 80);
native_layout!(IClassFactory, 8, 8);
native_layout!(IClassFactoryVtbl, 40, 8, LockServer = 32);
native_layout!(IContextMenuVtbl, 48, 8, GetCommandString = 40);
native_layout!(IDataObject, 8, 8);
native_layout!(IDataObjectVtbl, 96, 8, EnumDAdvise = 88);
native_layout!(IEnumExplorerCommand, 8, 8);
native_layout!(IEnumExplorerCommandVtbl, 56, 8, Clone = 48);
native_layout!(IExplorerCommand, 8, 8);
native_layout!(IExplorerCommandVtbl, 88, 8, EnumSubCommands = 80);
native_layout!(IFileOpenDialog, 8, 8);
native_layout!(IFileOpenDialogVtbl, 232, 8, GetSelectedItems = 224);
native_layout!(IInspectable, 8, 8);
native_layout!(IInspectableVtbl, 48, 8, GetTrustLevel = 40);
native_layout!(IShellExtInitVtbl, 32, 8, Initialize = 24);
native_layout!(IShellItem, 8, 8);
native_layout!(IShellItemArray, 8, 8);
native_layout!(IShellItemArrayVtbl, 80, 8, EnumItems = 72);
native_layout!(IShellItemVtbl, 64, 8, Compare = 56);
native_layout!(WINTRUST_FILE_INFO_, 32, 8);
native_layout!(_BLENDFUNCTION, 4, 1);
native_layout!(_BY_HANDLE_FILE_INFORMATION, 52, 4);
native_layout!(_CERT_CONTEXT, 40, 8, pbCertEncoded = 8, hCertStore = 32);
native_layout!(_CERT_INFO, 208, 8);
native_layout!(_CERT_PUBLIC_KEY_INFO, 48, 8);
native_layout!(_CMINVOKECOMMANDINFO, 56, 8);
native_layout!(
    _CMINVOKECOMMANDINFOEX,
    104,
    8,
    fMask = 4,
    lpParameters = 24,
    dwHotKey = 44,
    lpVerbW = 64,
    lpTitleW = 88
);
native_layout!(_CRYPTOAPI_BLOB, 16, 8);
native_layout!(_CRYPT_ALGORITHM_IDENTIFIER, 24, 8);
native_layout!(_CRYPT_BIT_BLOB, 24, 8);
native_layout!(_CRYPT_PROVIDER_CERT, 88, 8);
native_layout!(_CRYPT_PROVIDER_SGNR, 64, 8);
native_layout!(_FILETIME, 8, 4);
native_layout!(_FILE_BASIC_INFO, 40, 8);
native_layout!(_GUID, 16, 4, Data2 = 4);
native_layout!(_HD_ITEMW, 72, 8);
native_layout!(_HEAP_OPTIMIZE_RESOURCES_INFORMATION, 8, 4);
native_layout!(_ICONINFO, 32, 8);
native_layout!(_LARGE_INTEGER, 8, 8);
native_layout!(_LARGE_INTEGER_anon, 8, 4);
native_layout!(_LARGE_INTEGER_u, 8, 4);
native_layout!(_MEMORYSTATUSEX, 64, 8);
native_layout!(_MEMORY_BASIC_INFORMATION, 48, 8, RegionSize = 24, State = 32);
native_layout!(_OSVERSIONINFOW, 276, 4);
native_layout!(_OVERLAPPED, 32, 8, InternalHigh = 8);
native_layout!(_OVERLAPPED_anon, 8, 8);
native_layout!(_OVERLAPPED_anon_anon, 8, 4);
native_layout!(_PROCESS_INFORMATION, 24, 8);
native_layout!(_RTL_CONDITION_VARIABLE, 8, 8);
native_layout!(_RTL_CRITICAL_SECTION, 40, 8);
native_layout!(_RTL_SRWLOCK, 8, 8);
native_layout!(_SHELLEXECUTEINFOW, 112, 8, lpIDList = 64);
native_layout!(_STARTUPINFOA, 104, 8);
native_layout!(_STARTUPINFOEXW, 112, 8, lpAttributeList = 104);
native_layout!(_STARTUPINFOW, 104, 8);
native_layout!(_SYSTEM_INFO, 48, 8);
native_layout!(_SYSTEM_INFO_anon, 4, 4);
native_layout!(_SYSTEM_INFO_anon_anon, 4, 2);
native_layout!(_WIN32_FILE_ATTRIBUTE_DATA, 36, 4);
native_layout!(_WIN32_FIND_DATAA, 320, 4);
native_layout!(
    _WIN32_FIND_DATAW,
    592,
    4,
    ftCreationTime = 4,
    nFileSizeHigh = 28,
    dwReserved1 = 40
);
native_layout!(_WINHTTP_URL_COMPONENTS, 104, 8);
native_layout!(_WINTRUST_DATA, 88, 8);
native_layout!(_WINTRUST_DATA_anon, 8, 8);
native_layout!(__FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress, 8, 8);
native_layout!(__FIAsyncOperationWithProgressCompletedHandler_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgressVtbl, 32, 8, Invoke = 24);
native_layout!(__FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgress, 8, 8);
native_layout!(__FIAsyncOperationWithProgress_2_Windows__CManagement__CDeployment__CDeploymentResult_Windows__CManagement__CDeployment__CDeploymentProgressVtbl, 88, 8, GetResults = 80);
native_layout!(__FIIterable_1_Windows__CApplicationModel__CPackage, 8, 8);
native_layout!(
    __FIIterable_1_Windows__CApplicationModel__CPackageVtbl,
    56,
    8,
    First = 48
);
native_layout!(__FIIterator_1_Windows__CApplicationModel__CPackage, 8, 8);
native_layout!(
    __FIIterator_1_Windows__CApplicationModel__CPackageVtbl,
    80,
    8,
    GetMany = 72
);
native_layout!(__x_ABI_CWindows_CApplicationModel_CIPackage, 8, 8);
native_layout!(__x_ABI_CWindows_CApplicationModel_CIPackage3, 8, 8);
native_layout!(
    __x_ABI_CWindows_CApplicationModel_CIPackage3Vtbl,
    72,
    8,
    GetAppListEntriesAsync = 64
);
native_layout!(__x_ABI_CWindows_CApplicationModel_CIPackage8, 8, 8);
native_layout!(
    __x_ABI_CWindows_CApplicationModel_CIPackage8Vtbl,
    144,
    8,
    get_IsStub = 136
);
native_layout!(__x_ABI_CWindows_CApplicationModel_CIPackageId, 8, 8);
native_layout!(
    __x_ABI_CWindows_CApplicationModel_CIPackageIdVtbl,
    112,
    8,
    get_FamilyName = 104
);
native_layout!(__x_ABI_CWindows_CApplicationModel_CIPackageStatus, 8, 8);
native_layout!(
    __x_ABI_CWindows_CApplicationModel_CIPackageStatusVtbl,
    144,
    8,
    get_DeploymentInProgress = 136
);
native_layout!(
    __x_ABI_CWindows_CApplicationModel_CIPackageVtbl,
    80,
    8,
    get_Dependencies = 72
);
native_layout!(__x_ABI_CWindows_CFoundation_CIUriRuntimeClass, 8, 8);
native_layout!(__x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactory, 8, 8);
native_layout!(
    __x_ABI_CWindows_CFoundation_CIUriRuntimeClassFactoryVtbl,
    64,
    8,
    CreateWithRelativeUri = 56
);
native_layout!(
    __x_ABI_CWindows_CFoundation_CIUriRuntimeClassVtbl,
    184,
    8,
    CombineUri = 176
);
native_layout!(
    __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResult,
    8,
    8
);
native_layout!(
    __x_ABI_CWindows_CManagement_CDeployment_CIDeploymentResultVtbl,
    72,
    8,
    get_ExtendedErrorCode = 64
);
native_layout!(
    __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager,
    8,
    8
);
native_layout!(
    __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2,
    8,
    8
);
native_layout!(
    __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager2Vtbl,
    128,
    8,
    StageUserDataAsync = 120
);
native_layout!(
    __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9,
    8,
    8
);
native_layout!(
    __x_ABI_CWindows_CManagement_CDeployment_CIPackageManager9Vtbl,
    104,
    8,
    GetPackageStubPreference = 96
);
native_layout!(
    __x_ABI_CWindows_CManagement_CDeployment_CIPackageManagerVtbl,
    176,
    8,
    FindPackageByUserSecurityIdPackageFullName = 168
);
native_layout!(
    __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptions,
    8,
    8
);
native_layout!(
    __x_ABI_CWindows_CManagement_CDeployment_CIRegisterPackageOptionsVtbl,
    224,
    8,
    put_DeferRegistrationWhenPackagesAreInUse = 216
);
native_layout!(_browseinfoW, 64, 8);
native_layout!(tagBITMAP, 32, 8);
native_layout!(tagBITMAPINFO, 44, 4);
native_layout!(tagBITMAPINFOHEADER, 40, 4);
native_layout!(tagCOMBOBOXINFO, 64, 8);
native_layout!(tagCREATESTRUCTW, 80, 8);
native_layout!(
    tagDRAWITEMSTRUCT,
    64,
    8,
    CtlID = 4,
    itemState = 16,
    rcItem = 40
);
native_layout!(tagFORMATETC, 32, 8);
native_layout!(tagINITCOMMONCONTROLSEX, 8, 4);
native_layout!(tagLVCOLUMNW, 56, 8);
native_layout!(
    tagLVITEMW,
    88,
    8,
    iItem = 4,
    stateMask = 16,
    iImage = 36,
    iGroupId = 52,
    piColFmt = 72
);
native_layout!(tagLVKEYDOWN, 30, 1);
native_layout!(tagMENUITEMINFOW, 80, 8);
native_layout!(tagMSG, 48, 8, message = 8, time = 32);
native_layout!(tagNMCUSTOMDRAWINFO, 80, 8);
native_layout!(tagNMHDR, 24, 8, idFrom = 8);
native_layout!(
    tagNMLISTVIEW,
    64,
    8,
    iItem = 24,
    uOldState = 36,
    lParam = 56
);
native_layout!(tagNMLVCUSTOMDRAW, 136, 8);
native_layout!(tagOFNW, 152, 8);
native_layout!(tagPAINTSTRUCT, 72, 8);
native_layout!(tagPOINT, 8, 4);
native_layout!(tagPROCESSENTRY32W, 568, 8);
native_layout!(tagRECT, 16, 4);
native_layout!(tagRGBQUAD, 4, 1);
native_layout!(tagSIZE, 8, 4);
native_layout!(tagSTGMEDIUM, 24, 8);
native_layout!(tagSTGMEDIUM_anon, 8, 8);
native_layout!(
    tagWNDCLASSEXW,
    80,
    8,
    style = 4,
    cbWndExtra = 20,
    hCursor = 40,
    lpszClassName = 64
);
native_layout!(tagWNDCLASSW, 72, 8);

#[link(name = "synchronization")]
extern "system" {
    pub(crate) fn WaitOnAddress(
        address: *mut usize,
        previous: *const usize,
        size: usize,
        timeout: u32,
    ) -> i32;
    pub(crate) fn WakeByAddressAll(address: *mut usize);
}
