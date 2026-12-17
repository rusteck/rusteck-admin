//! Compatibility shim: implementation lives in [`crate::modules::users`].

pub use crate::modules::users::{
    CreateUserReq, ImportError, ImportResult, ResetPasswordReq, UpdateUserReq, UserQuery, UserVo, UsersStatusReq,
    non_empty, routes,
};
