//! Tauri shell for the Svelte experiment frontend.

use std::sync::{Arc, Mutex};

use stemma_flow::bridge::{
    AppService, BookmarkDto, BootstrapDto, GraphSceneDto, PeoplePageDto, PeoplePageRequestDto,
    PersonInspectorDto, PollDto,
};
use stemma_flow::config::AppConfig;
use stemma_flow::db::people::PersonDetails;
use tauri::State;

type SharedService = Arc<Mutex<AppService>>;

async fn run_blocking<T, F>(service: SharedService, task: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&mut AppService) -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        let mut service = service
            .lock()
            .map_err(|_| "application state lock poisoned".to_string())?;
        task(&mut service)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn bootstrap(state: State<'_, SharedService>) -> Result<BootstrapDto, String> {
    run_blocking(state.inner().clone(), |service| service.bootstrap()).await
}

#[tauri::command]
async fn open_tree(state: State<'_, SharedService>, path: String) -> Result<BootstrapDto, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.open_tree(&path)
    })
    .await
}

#[tauri::command]
async fn create_tree(
    state: State<'_, SharedService>,
    path: String,
) -> Result<BootstrapDto, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.create_tree(&path)
    })
    .await
}

#[tauri::command]
async fn close_tree(state: State<'_, SharedService>) -> Result<BootstrapDto, String> {
    run_blocking(state.inner().clone(), |service| service.close_tree()).await
}

#[tauri::command]
async fn graph_scene(state: State<'_, SharedService>) -> Result<GraphSceneDto, String> {
    run_blocking(state.inner().clone(), |service| service.graph_scene()).await
}

#[tauri::command]
async fn people_page(
    state: State<'_, SharedService>,
    request: PeoplePageRequestDto,
) -> Result<PeoplePageDto, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.people_page(request)
    })
    .await
}

#[tauri::command]
async fn select_person(
    state: State<'_, SharedService>,
    person: Option<String>,
) -> Result<Option<PersonInspectorDto>, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.select_person(person)
    })
    .await
}

#[tauri::command]
async fn person_inspector(
    state: State<'_, SharedService>,
    person: String,
) -> Result<PersonInspectorDto, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.person_inspector(&person)
    })
    .await
}

#[tauri::command]
async fn save_person(
    state: State<'_, SharedService>,
    person: String,
    details: PersonDetails,
) -> Result<PersonInspectorDto, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.save_person(&person, details)
    })
    .await
}

#[tauri::command]
async fn add_person(
    state: State<'_, SharedService>,
    details: PersonDetails,
) -> Result<PersonInspectorDto, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.add_person(details)
    })
    .await
}

#[tauri::command]
async fn set_root(
    state: State<'_, SharedService>,
    person: Option<String>,
) -> Result<BootstrapDto, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.set_root(person)
    })
    .await
}

#[tauri::command]
async fn toggle_bookmark(
    state: State<'_, SharedService>,
    person: String,
) -> Result<PersonInspectorDto, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.toggle_bookmark(&person)
    })
    .await
}

#[tauri::command]
async fn list_bookmarks(state: State<'_, SharedService>) -> Result<Vec<BookmarkDto>, String> {
    run_blocking(state.inner().clone(), |service| service.list_bookmarks()).await
}

#[tauri::command]
async fn remove_bookmark(
    state: State<'_, SharedService>,
    person: String,
) -> Result<Vec<BookmarkDto>, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.remove_bookmark(&person)
    })
    .await
}

#[tauri::command]
async fn set_config(
    state: State<'_, SharedService>,
    config: AppConfig,
) -> Result<BootstrapDto, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.set_config(config)
    })
    .await
}

#[tauri::command]
async fn set_language(
    state: State<'_, SharedService>,
    language: String,
) -> Result<BootstrapDto, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.set_language(&language)
    })
    .await
}

#[tauri::command]
async fn set_surname_first(
    state: State<'_, SharedService>,
    enabled: bool,
) -> Result<BootstrapDto, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.set_surname_first(enabled)
    })
    .await
}

#[tauri::command]
async fn start_import(
    state: State<'_, SharedService>,
    source: String,
) -> Result<BootstrapDto, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.start_import(&source)
    })
    .await
}

#[tauri::command]
async fn start_import_new(
    state: State<'_, SharedService>,
    source: String,
    target: String,
) -> Result<BootstrapDto, String> {
    run_blocking(state.inner().clone(), move |service| {
        service.start_import_new(&source, &target)
    })
    .await
}

#[tauri::command]
async fn cancel_import(state: State<'_, SharedService>) -> Result<BootstrapDto, String> {
    run_blocking(state.inner().clone(), |service| service.cancel_import()).await
}

#[tauri::command]
async fn poll_app(state: State<'_, SharedService>) -> Result<PollDto, String> {
    run_blocking(state.inner().clone(), |service| service.poll()).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Arc::new(Mutex::new(AppService::load())))
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            open_tree,
            create_tree,
            close_tree,
            graph_scene,
            people_page,
            select_person,
            person_inspector,
            save_person,
            add_person,
            set_root,
            toggle_bookmark,
            list_bookmarks,
            remove_bookmark,
            set_config,
            set_language,
            set_surname_first,
            start_import,
            start_import_new,
            cancel_import,
            poll_app,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Stemma Flow Tauri shell");
}
