# Order tracker example

Small, independent exercises to review together. The API uses Go, the browser code uses JavaScript, TypeScript and TSX, and Python summarizes delivered orders. These files deliberately contain review opportunities.

- Compare the nested decisions in web/fees.ts with the simple status view in web/Status.tsx.
- Decide what happens if one notification fails in web/alerts.js.
- Check cancellation and discarded results in api/worker.go.

From this folder, run `node --test web/*.test.js web/*.test.ts` on a Node version supporting TypeScript, `python3 -m unittest discover -s tools` for Python, and `cd api && go test ./...` with Go installed. The scanner only reads these files. The TSX component demonstrates syntax analysis and is not a bundled web app.
