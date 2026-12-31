import { selectedBoard } from "../../Acceptance/board.mjs";
import { verifyMcp } from "../../Conformance/Board/mcp-http.mjs";
import { sqliteFaults } from "../../Conformance/Board/sqlite.mjs";

await verifyMcp(selectedBoard(), sqliteFaults("rust"));
