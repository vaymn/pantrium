//! `/api` handlers, one module per entity. Each exposes `routes()`; [`crate::router`] merges them.

use chrono::NaiveDate;
use serde::Deserialize;

pub(crate) mod activities;
pub(crate) mod admin;
pub(crate) mod days;
pub(crate) mod dishes;
pub(crate) mod foods;
pub(crate) mod goals;
pub(crate) mod ingredients;
pub(crate) mod meals;
pub(crate) mod recipes;
pub(crate) mod weights;

#[derive(Deserialize)]
pub(crate) struct DayQuery {
    pub day: NaiveDate,
}

#[derive(Deserialize)]
pub(crate) struct RangeQuery {
    pub from: NaiveDate,
    pub to: NaiveDate,
}
