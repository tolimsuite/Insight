//! HTTP handlers for workflow definitions and tasks.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::header::LOCATION;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use uuid::Uuid;

use insight_application::targets::{DEFAULT_PAGE_SIZE, PageRequest, RoomServiceError};
use insight_application::workflow::{TaskListFilter, WorkflowError};
use insight_domain::workflow::{TaskStatus, TriggerStage};

use crate::http::dto::{
    CreateWorkflowTaskRequest, ListRoomsQuery, OperationPresetListResponse, OperationPresetRequest,
    OperationPresetResponse, ProblemDetails, RecipeListResponse, RecipeRequest, RecipeResponse,
    StepRunResponse, WorkflowListResponse, WorkflowRequest, WorkflowResponse,
    WorkflowTaskCancelResponse, WorkflowTaskDetailResponse, WorkflowTaskListQuery,
    WorkflowTaskListResponse, WorkflowTaskResponse, WorkflowValidateResponse,
};
use crate::http::error::{ApiError, RequestContext};
use crate::http::extract::{ApiJson, ApiPath, ApiQuery};
use crate::http::router::API_PREFIX;
use crate::http::state::AppState;

fn page_offset(
    query_page: Option<u32>,
    query_size: Option<u32>,
) -> Result<(PageRequest, u64), ApiError> {
    let page = PageRequest::new(
        query_page.unwrap_or(1),
        query_size.unwrap_or(DEFAULT_PAGE_SIZE),
    )
    .map_err(|error| ApiError::from(RoomServiceError::Invalid(error)))?;
    Ok((page, page.offset()))
}

/// List workflow definitions, newest updated first.
#[utoipa::path(
    get,
    path = "/workflows",
    tag = "workflows",
    params(ListRoomsQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of workflow definitions", body = WorkflowListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_workflows(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let (page, offset) = match page_offset(query.page, query.size) {
        Ok(page) => page,
        Err(error) => return context.reject(error),
    };
    let limit = page.size() + 1;
    let mut workflows = match state.workflows.list_workflows(limit, offset).await {
        Ok(workflows) => workflows,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let has_more = workflows.len() > page.size() as usize;
    workflows.truncate(page.size() as usize);
    Json(WorkflowListResponse {
        items: workflows.into_iter().map(WorkflowResponse::from).collect(),
        page: page.page(),
        size: page.size(),
        has_more,
    })
    .into_response()
}

/// Create a workflow definition.
#[utoipa::path(
    post,
    path = "/workflows",
    tag = "workflows",
    request_body = WorkflowRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 201, description = "Workflow created", body = WorkflowResponse),
        (status = 400, description = "Invalid workflow", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn create_workflow(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<WorkflowRequest>,
) -> Response {
    let definition = request.into_definition(Uuid::now_v7());
    if let Err(error) = state.workflows.save_workflow(&definition).await {
        return context.reject(ApiError::from(error));
    }
    let location = format!("{API_PREFIX}/workflows/{}", definition.id);
    let mut response = (
        StatusCode::CREATED,
        Json(WorkflowResponse::from(definition)),
    )
        .into_response();
    response.headers_mut().insert(
        LOCATION,
        HeaderValue::from_str(&location).expect("workflow location is a valid header value"),
    );
    response
}

/// Validate a workflow definition without persisting it.
#[utoipa::path(
    post,
    path = "/workflows/validate",
    tag = "workflows",
    request_body = WorkflowRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Workflow is valid", body = WorkflowValidateResponse),
        (status = 400, description = "Invalid workflow", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn validate_workflow(
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<WorkflowRequest>,
) -> Response {
    let definition = request.into_definition(Uuid::now_v7());
    context.finish(
        definition
            .validate()
            .map(|()| Json(WorkflowValidateResponse { valid: true }).into_response())
            .map_err(|error| ApiError::from(WorkflowError::Validation(error))),
    )
}

/// Return one workflow definition.
#[utoipa::path(
    get,
    path = "/workflows/{id}",
    tag = "workflows",
    params(("id" = Uuid, Path, description = "Workflow identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A workflow definition", body = WorkflowResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Workflow not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_workflow(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    match state.workflows.find_workflow(id).await {
        Ok(Some(workflow)) => Json(WorkflowResponse::from(workflow)).into_response(),
        Ok(None) => context.reject(ApiError::workflow_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Update a workflow definition.
#[utoipa::path(
    put,
    path = "/workflows/{id}",
    tag = "workflows",
    params(("id" = Uuid, Path, description = "Workflow identifier")),
    request_body = WorkflowRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Workflow updated", body = WorkflowResponse),
        (status = 400, description = "Invalid workflow", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Workflow not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_workflow(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<WorkflowRequest>,
) -> Response {
    match state.workflows.find_workflow(id).await {
        Ok(Some(_)) => {}
        Ok(None) => return context.reject(ApiError::workflow_not_found()),
        Err(error) => return context.reject(ApiError::from(error)),
    }
    let definition = request.into_definition(id);
    context.finish(
        state
            .workflows
            .save_workflow(&definition)
            .await
            .map(|()| Json(WorkflowResponse::from(definition)).into_response())
            .map_err(ApiError::from),
    )
}

/// Delete a workflow definition.
#[utoipa::path(
    delete,
    path = "/workflows/{id}",
    tag = "workflows",
    params(("id" = Uuid, Path, description = "Workflow identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "Workflow deleted"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Workflow not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn delete_workflow(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    match state.workflows.delete_workflow(id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => context.reject(ApiError::workflow_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// List operation presets, newest updated first.
#[utoipa::path(
    get,
    path = "/workflow-presets",
    tag = "workflows",
    params(ListRoomsQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of operation presets", body = OperationPresetListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_workflow_presets(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let (page, offset) = match page_offset(query.page, query.size) {
        Ok(page) => page,
        Err(error) => return context.reject(error),
    };
    let limit = page.size() + 1;
    let mut presets = match state.workflows.list_presets(limit, offset).await {
        Ok(presets) => presets,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let has_more = presets.len() > page.size() as usize;
    presets.truncate(page.size() as usize);
    Json(OperationPresetListResponse {
        items: presets
            .into_iter()
            .map(OperationPresetResponse::from)
            .collect(),
        page: page.page(),
        size: page.size(),
        has_more,
    })
    .into_response()
}

/// Create an operation preset.
#[utoipa::path(
    post,
    path = "/workflow-presets",
    tag = "workflows",
    request_body = OperationPresetRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 201, description = "Operation preset created", body = OperationPresetResponse),
        (status = 400, description = "Invalid operation preset", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn create_workflow_preset(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<OperationPresetRequest>,
) -> Response {
    let preset = request.into_preset(Uuid::now_v7());
    if let Err(error) = state.workflows.save_preset(&preset).await {
        return context.reject(ApiError::from(error));
    }
    let location = format!("{API_PREFIX}/workflow-presets/{}", preset.id);
    let mut response = (
        StatusCode::CREATED,
        Json(OperationPresetResponse::from(preset)),
    )
        .into_response();
    response.headers_mut().insert(
        LOCATION,
        HeaderValue::from_str(&location)
            .expect("operation preset location is a valid header value"),
    );
    response
}

/// Return one operation preset.
#[utoipa::path(
    get,
    path = "/workflow-presets/{id}",
    tag = "workflows",
    params(("id" = Uuid, Path, description = "Operation preset identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "An operation preset", body = OperationPresetResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Operation preset not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_workflow_preset(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    match state.workflows.find_preset(id).await {
        Ok(Some(preset)) => Json(OperationPresetResponse::from(preset)).into_response(),
        Ok(None) => context.reject(ApiError::operation_preset_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Update an operation preset.
#[utoipa::path(
    put,
    path = "/workflow-presets/{id}",
    tag = "workflows",
    params(("id" = Uuid, Path, description = "Operation preset identifier")),
    request_body = OperationPresetRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Operation preset updated", body = OperationPresetResponse),
        (status = 400, description = "Invalid operation preset", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Operation preset not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_workflow_preset(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<OperationPresetRequest>,
) -> Response {
    let existing = match state.workflows.find_preset(id).await {
        Ok(Some(existing)) => existing,
        Ok(None) => return context.reject(ApiError::operation_preset_not_found()),
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let preset = request.into_preset_update(&existing);
    context.finish(
        state
            .workflows
            .save_preset(&preset)
            .await
            .map(|()| Json(OperationPresetResponse::from(preset)).into_response())
            .map_err(ApiError::from),
    )
}

/// Delete an operation preset.
#[utoipa::path(
    delete,
    path = "/workflow-presets/{id}",
    tag = "workflows",
    params(("id" = Uuid, Path, description = "Operation preset identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "Operation preset deleted"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Operation preset not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn delete_workflow_preset(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    match state.workflows.delete_preset(id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => context.reject(ApiError::operation_preset_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// List workflow recipes, newest updated first.
#[utoipa::path(
    get,
    path = "/workflow-recipes",
    tag = "workflows",
    params(ListRoomsQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of workflow recipes", body = RecipeListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_workflow_recipes(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<ListRoomsQuery>,
) -> Response {
    let (page, offset) = match page_offset(query.page, query.size) {
        Ok(page) => page,
        Err(error) => return context.reject(error),
    };
    let limit = page.size() + 1;
    let mut recipes = match state.workflows.list_recipes(limit, offset).await {
        Ok(recipes) => recipes,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let has_more = recipes.len() > page.size() as usize;
    recipes.truncate(page.size() as usize);
    Json(RecipeListResponse {
        items: recipes.into_iter().map(RecipeResponse::from).collect(),
        page: page.page(),
        size: page.size(),
        has_more,
    })
    .into_response()
}

/// Create a workflow recipe.
#[utoipa::path(
    post,
    path = "/workflow-recipes",
    tag = "workflows",
    request_body = RecipeRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 201, description = "Workflow recipe created", body = RecipeResponse),
        (status = 400, description = "Invalid workflow recipe", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn create_workflow_recipe(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<RecipeRequest>,
) -> Response {
    let recipe = request.into_recipe(Uuid::now_v7());
    if let Err(error) = state.workflows.save_recipe(&recipe).await {
        return context.reject(ApiError::from(error));
    }
    let location = format!("{API_PREFIX}/workflow-recipes/{}", recipe.id);
    let mut response = (StatusCode::CREATED, Json(RecipeResponse::from(recipe))).into_response();
    response.headers_mut().insert(
        LOCATION,
        HeaderValue::from_str(&location).expect("workflow recipe location is a valid header value"),
    );
    response
}

/// Return one workflow recipe.
#[utoipa::path(
    get,
    path = "/workflow-recipes/{id}",
    tag = "workflows",
    params(("id" = Uuid, Path, description = "Workflow recipe identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A workflow recipe", body = RecipeResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Workflow recipe not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_workflow_recipe(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    match state.workflows.find_recipe(id).await {
        Ok(Some(recipe)) => Json(RecipeResponse::from(recipe)).into_response(),
        Ok(None) => context.reject(ApiError::recipe_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// Update a workflow recipe.
#[utoipa::path(
    put,
    path = "/workflow-recipes/{id}",
    tag = "workflows",
    params(("id" = Uuid, Path, description = "Workflow recipe identifier")),
    request_body = RecipeRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "Workflow recipe updated", body = RecipeResponse),
        (status = 400, description = "Invalid workflow recipe", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Workflow recipe not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn update_workflow_recipe(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<RecipeRequest>,
) -> Response {
    let existing = match state.workflows.find_recipe(id).await {
        Ok(Some(existing)) => existing,
        Ok(None) => return context.reject(ApiError::recipe_not_found()),
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let recipe = request.into_recipe_update(&existing);
    context.finish(
        state
            .workflows
            .save_recipe(&recipe)
            .await
            .map(|()| Json(RecipeResponse::from(recipe)).into_response())
            .map_err(ApiError::from),
    )
}

/// Delete a workflow recipe.
#[utoipa::path(
    delete,
    path = "/workflow-recipes/{id}",
    tag = "workflows",
    params(("id" = Uuid, Path, description = "Workflow recipe identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 204, description = "Workflow recipe deleted"),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Workflow recipe not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn delete_workflow_recipe(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    match state.workflows.delete_recipe(id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => context.reject(ApiError::recipe_not_found()),
        Err(error) => context.reject(ApiError::from(error)),
    }
}

/// List persisted workflow tasks, newest first.
#[utoipa::path(
    get,
    path = "/workflow-tasks",
    tag = "workflows",
    params(WorkflowTaskListQuery),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A page of workflow tasks", body = WorkflowTaskListResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn list_workflow_tasks(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiQuery(query): ApiQuery<WorkflowTaskListQuery>,
) -> Response {
    let (page, offset) = match page_offset(query.page, query.size) {
        Ok(page) => page,
        Err(error) => return context.reject(error),
    };
    let status = match query.status.as_deref() {
        Some(value) => match TaskStatus::parse(value) {
            Some(status) => Some(status),
            None => {
                return context.reject(ApiError::bad_request(
                    "INVALID_WORKFLOW_TASK_FILTER",
                    format!("unknown task status `{value}`"),
                ));
            }
        },
        None => None,
    };
    let stage = match query.stage.as_deref() {
        Some(value) => match TriggerStage::parse(value) {
            Some(stage) => Some(stage),
            None => {
                return context.reject(ApiError::bad_request(
                    "INVALID_WORKFLOW_TASK_FILTER",
                    format!("unknown trigger stage `{value}`"),
                ));
            }
        },
        None => None,
    };
    let filter = TaskListFilter {
        workflow_id: query.workflow_id,
        status,
        stage,
    };
    let repository = state.workflows.repository();
    let items = match repository.list_tasks(filter, page.size(), offset).await {
        Ok(items) => items,
        Err(error) => {
            return context.reject(ApiError::from(WorkflowError::Repository(error)));
        }
    };
    let total = match repository.count_tasks(filter).await {
        Ok(total) => total,
        Err(error) => {
            return context.reject(ApiError::from(WorkflowError::Repository(error)));
        }
    };
    Json(WorkflowTaskListResponse {
        items: items.into_iter().map(WorkflowTaskResponse::from).collect(),
        total,
        page: page.page(),
        size: page.size(),
    })
    .into_response()
}

/// Create and enqueue a workflow task.
#[utoipa::path(
    post,
    path = "/workflow-tasks",
    tag = "workflows",
    request_body = CreateWorkflowTaskRequest,
    security(("sessionCookie" = [])),
    responses(
        (status = 201, description = "Workflow task created and queued", body = WorkflowTaskResponse),
        (status = 400, description = "Invalid workflow task", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Workflow not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn create_workflow_task(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiJson(request): ApiJson<CreateWorkflowTaskRequest>,
) -> Response {
    let workflow = match state.workflows.find_workflow(request.workflow_id).await {
        Ok(Some(workflow)) => workflow,
        Ok(None) => return context.reject(ApiError::workflow_not_found()),
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let mut task = match state
        .workflows
        .create_task(&workflow, request.inputs, request.metadata.into())
        .await
    {
        Ok(task) => task,
        Err(error) => return context.reject(ApiError::from(error)),
    };
    let has_association = request.room_id.is_some()
        || request.live_session_id.is_some()
        || request.recording_segment_id.is_some();
    if has_association {
        task.room_id = request.room_id;
        task.live_session_id = request.live_session_id;
        task.recording_segment_id = request.recording_segment_id;
        let repository = state.workflows.repository();
        if let Err(error) = repository.update_task(&task).await {
            return context.reject(ApiError::from(WorkflowError::Repository(error)));
        }
    }
    let _queued = state.workflow_queue.submit_task(task.id);
    let location = format!("{API_PREFIX}/workflow-tasks/{}", task.id);
    let mut response =
        (StatusCode::CREATED, Json(WorkflowTaskResponse::from(task))).into_response();
    response.headers_mut().insert(
        LOCATION,
        HeaderValue::from_str(&location).expect("task location is a valid header value"),
    );
    response
}

/// Return one workflow task with its step runs.
#[utoipa::path(
    get,
    path = "/workflow-tasks/{id}",
    tag = "workflows",
    params(("id" = Uuid, Path, description = "Workflow task identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 200, description = "A workflow task with step runs", body = WorkflowTaskDetailResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Workflow task not found", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn get_workflow_task(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    let repository = state.workflows.repository();
    let task = match repository.find_task(id).await {
        Ok(Some(task)) => task,
        Ok(None) => {
            return context.reject(ApiError::from(WorkflowError::TaskNotFound(id)));
        }
        Err(error) => {
            return context.reject(ApiError::from(WorkflowError::Repository(error)));
        }
    };
    let steps = match repository.list_step_runs(id).await {
        Ok(steps) => steps,
        Err(error) => {
            return context.reject(ApiError::from(WorkflowError::Repository(error)));
        }
    };
    Json(WorkflowTaskDetailResponse {
        task: WorkflowTaskResponse::from(task),
        steps: steps.into_iter().map(StepRunResponse::from).collect(),
    })
    .into_response()
}

/// Request cancellation of a queued or running workflow task.
#[utoipa::path(
    post,
    path = "/workflow-tasks/{id}/cancel",
    tag = "workflows",
    params(("id" = Uuid, Path, description = "Workflow task identifier")),
    security(("sessionCookie" = [])),
    responses(
        (status = 202, description = "Cancellation requested", body = WorkflowTaskCancelResponse),
        (status = 400, description = "Invalid request", body = ProblemDetails),
        (status = 401, description = "Authentication required", body = ProblemDetails),
        (status = 403, description = "Administrator access required", body = ProblemDetails),
        (status = 404, description = "Workflow task not found", body = ProblemDetails),
        (status = 409, description = "Workflow task is not active", body = ProblemDetails),
        (status = 500, description = "Internal server error", body = ProblemDetails)
    )
)]
pub async fn cancel_workflow_task(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    ApiPath(id): ApiPath<Uuid>,
) -> Response {
    let repository = state.workflows.repository();
    match repository.find_task(id).await {
        Ok(Some(_)) => {}
        Ok(None) => {
            return context.reject(ApiError::from(WorkflowError::TaskNotFound(id)));
        }
        Err(error) => {
            return context.reject(ApiError::from(WorkflowError::Repository(error)));
        }
    }
    if state.workflow_queue.cancel(id) {
        (
            StatusCode::ACCEPTED,
            Json(WorkflowTaskCancelResponse {
                task_id: id,
                cancellation_requested: true,
            }),
        )
            .into_response()
    } else {
        context.reject(ApiError::workflow_task_not_active())
    }
}
