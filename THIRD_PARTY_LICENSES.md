# Third-Party Licenses and Attributions

`rubedopdf` itself is licensed under the [MIT License](LICENSE). When building or redistributing `rubedopdf` alongside `libpdfium.so`, the following third-party licenses apply:

---

## 1. PDFium (Google / Chromium)

`rubedopdf` dynamically links against **PDFium** (`libpdfium.so`). PDFium is licensed under a BSD-style 3-Clause license (the Chromium/PDFium license), and includes permissive third-party components (such as FreeType, OpenJPEG, libjpeg-turbo, and ICU).

- Upstream project: <https://pdfium.googlesource.com/pdfium/>
- Neither Google Inc. nor the PDFium contributors endorse or promote `rubedopdf`.

```text
Copyright 2014 The PDFium Authors. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

   * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
   * Neither the name of Google Inc. nor the names of its
contributors may be used to endorse or promote products derived from
this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

---

## 2. `bblanchon/pdfium-binaries`

Precompiled `libpdfium.so` binaries are fetched at build time from [`bblanchon/pdfium-binaries`](https://github.com/bblanchon/pdfium-binaries), which is licensed under the MIT License:

```text
MIT License

Copyright (c) 2018-2026 Benoît Blanchon

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

---

## 3. Rust Crate Dependencies

`rubedopdf` uses open-source Rust crates declared in `Cargo.toml` and pinned in `Cargo.lock` (including `iced`, `pdfium-render`, `rusqlite`, `clap`, `serde`, `toml`, `rfd`, `image`, `dirs`, `once_cell`, `log`, and `env_logger`), each governed by its respective MIT / Apache-2.0 / BSD license.


---

## Kokoro-82M, `misaki-rs`, and `ort` (ONNX Runtime)

- **Kokoro-82M** (neural TTS weights, downloaded on demand): Apache-2.0
- **`misaki-rs`** (English G2P): Apache-2.0
- **`ort` / ONNX Runtime** (embedded inference engine): MIT
