import { selectedBoard } from "../../Acceptance/board.mjs";
import { verifyHandoff } from "../../Conformance/WorkRecords/gateway.mjs";
import { sqliteFaults } from "../../Conformance/Board/sqlite.mjs";

await verifyHandoff(selectedBoard(), sqliteFaults("rust"));
