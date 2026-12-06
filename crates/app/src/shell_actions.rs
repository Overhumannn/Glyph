use std::path::Path;

use windows::{
    ApplicationModel::DataTransfer::{DataPackage, DataRequestedEventArgs, DataTransferManager},
    Foundation::TypedEventHandler,
    Storage::{IStorageItem, StorageFile},
    Win32::{
        Foundation::HWND,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
        UI::Shell::{
            FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE,
            FileOperation, IDataTransferManagerInterop, IFileOperation, IShellItem,
            SHCreateItemFromParsingName,
        },
    },
    core::{HSTRING, Interface, Result, factory},
};
use windows_collections::IIterable;

pub(crate) fn recycle(path: &Path) -> std::result::Result<(), String> {
    // A GPUI pool thread may already belong to a different COM apartment.
    std::thread::scope(|scope| scope.spawn(|| recycle_on_sta(path)).join())
        .map_err(|_| "Windows stopped the file operation".to_owned())?
}

fn recycle_on_sta(path: &Path) -> std::result::Result<(), String> {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() }.map_err(|e| e.to_string())?;
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }
    let _apartment = Apartment;
    let result: Result<bool> = (|| unsafe {
        let operation: IFileOperation =
            CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
        operation.SetOperationFlags(
            FOFX_RECYCLEONDELETE
                | FOFX_EARLYFAILURE
                | FOF_SILENT
                | FOF_NOCONFIRMATION
                | FOF_NOERRORUI,
        )?;
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
        operation.DeleteItem(&item, None)?;
        #[cfg(feature = "perf-probes")]
        crate::perf::mark("recycle-queued");
        operation.PerformOperations()?;
        #[cfg(feature = "perf-probes")]
        crate::perf::mark("recycle-performed");
        Ok(operation.GetAnyOperationsAborted()?.as_bool())
    })();
    match result {
        Ok(false) if !path.try_exists().map_err(|e| e.to_string())? => Ok(()),
        Ok(_) => Err("Windows could not move this file to the Recycle Bin".into()),
        Err(error) => Err(error.to_string()),
    }
}

pub(crate) type ShareItem = windows::core::AgileReference<IStorageItem>;

pub(crate) fn share_reference(file: StorageFile) -> Result<ShareItem> {
    ShareItem::new(&file.cast()?)
}

pub(crate) async fn share_item(path: &Path) -> Result<ShareItem> {
    let operation: windows_future::IAsyncOperation<StorageFile> =
        StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?;
    share_reference(operation.await?)
}

fn set_attachment(data: &DataPackage, item: &IStorageItem) -> Result<()> {
    data.Properties()?.SetTitle(&item.Name()?)?;
    let items: IIterable<IStorageItem> = vec![Some(item.clone())].into();
    data.SetStorageItemsReadOnly(&items)
}

pub(crate) struct FileShare {
    manager: DataTransferManager,
    token: i64,
}

impl FileShare {
    pub(crate) fn for_hwnd(hwnd: HWND, item: ShareItem) -> std::result::Result<Self, String> {
        let show = || -> Result<Self> {
            let interop: IDataTransferManagerInterop = factory::<DataTransferManager, _>()?;
            let manager: DataTransferManager = unsafe { interop.GetForWindow(hwnd)? };
            let token = manager.DataRequested(&TypedEventHandler::<
                DataTransferManager,
                DataRequestedEventArgs,
            >::new(move |_, args| {
                set_attachment(&args.ok()?.Request()?.Data()?, &item.resolve()?)
            }))?;
            let share = Self { manager, token };
            unsafe {
                interop.ShowShareUIForWindow(hwnd)?;
            }
            Ok(share)
        };
        show().map_err(|e| e.to_string())
    }
}

impl Drop for FileShare {
    fn drop(&mut self) {
        let _ = self.manager.RemoveDataRequested(self.token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_package_contains_the_selected_file() -> Result<()> {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("Проверка.pdf");
        std::fs::write(&path, b"%PDF-1.7").unwrap();
        unsafe {
            CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED).ok()?;
        }
        let result = (|| -> Result<()> {
            let file =
                StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.get()?;
            let item = share_reference(file)?.resolve()?;
            let package = DataPackage::new()?;
            set_attachment(&package, &item)?;
            let selected = package.GetView()?.GetStorageItemsAsync()?.get()?;
            assert_eq!(selected.Size()?, 1);
            let shared_path = selected.GetAt(0)?.Path()?.to_os_string();
            assert_eq!(
                std::fs::canonicalize(shared_path).unwrap(),
                std::fs::canonicalize(&path).unwrap()
            );
            Ok(())
        })();
        unsafe {
            CoUninitialize();
        }
        result
    }
}
