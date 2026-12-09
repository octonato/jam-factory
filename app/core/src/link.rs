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

//! The `jam-board://open` link that opens a worktree in its own Jam Board window.

use std::path::Path;

use url::Url;

const LINK: &str = "jam-board://open";

/// Returns the `jam-board://open?path=…` link to the worktree at `path`.
pub fn open_link(path: &Path) -> Result<Url, String> {
    let path = path
        .to_str()
        .ok_or_else(|| format!("{} is not valid UTF-8", path.display()))?;

    let mut url = Url::parse(LINK).map_err(|e| e.to_string())?;
    url.query_pairs_mut().append_pair("path", path);

    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_carries_the_encoded_path() {
        let url = open_link(Path::new("/a/feature x+y")).unwrap();

        assert_eq!(url.as_str(), "jam-board://open?path=%2Fa%2Ffeature+x%2By");
        assert_eq!(
            url.query_pairs().find(|(key, _)| key == "path").unwrap().1,
            "/a/feature x+y"
        );
    }
}
