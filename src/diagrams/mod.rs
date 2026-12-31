// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! One module per diagram kind. Each owns its grammar, model and notation.

pub mod activity;
mod box_grammar;
mod boxes;
pub mod component;
mod connectors;
pub mod engine;
pub mod package;
#[cfg(test)]
mod quality;
pub mod sequence;
pub mod state;
pub mod style;
