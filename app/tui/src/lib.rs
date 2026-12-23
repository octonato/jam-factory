// Copyright 2026 Renato Cavalcanti
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Jam Board, the terminal app that shows my worktrees and the PRs I review, read from `jam-factory-server`.

pub mod actions;
pub mod agents;
pub mod app;
pub mod board;
pub mod branch;
pub mod client;
pub mod feed;
pub mod filter;
pub mod help;
pub mod hidden;
pub mod model;
pub mod poll;
pub mod refresh;
pub mod rex;
pub mod rex_template;
pub mod run;
pub mod runner;
pub mod stack;
pub mod stats;
pub mod ui;
