// Reuse the real persisted record, delivery and card seeded by the projection checks.
import { randomUUID } from "node:crypto";
import { products } from "../../Performance/fixture.mjs";

export async function queryParameters(send, { path, card }) {
  const records = path + "/records/human";
  for (const workflow_id of ["visit", "plan", "draft", "renew"]) {
    await send(records + "/commands", "POST", {
      service_contract_version: "framework-board/1", workflow_id, operation_id: "start-" + workflow_id,
      expected_revision: 0, type: "create_workflow", payload: {
        title: workflow_id === "plan" ? "A 班" : "B 班", goal: "核對時段", authorized_scope: "門診",
        workflow_kind: "audit", owner_skill: "ops", next_step: "排定工作", next_owner: "ops",
      },
    });
  }

  const paging = ["", "offset=-1", "limit=1", "limit=+1", "limit=1&LiMiT=2", "limit=-1", "limit=", "limit=abc",
    "limit=2147483648", "limit=-2147483648", "limit=%2b2", "limit=%201%20", "LIMIT=2", "offset=5000",
    "offset=2&offset=2", "offset=1&limit=2", "limit=101", "limit=0"];
  const source = "/api/local/source-catalog";
  for (const query of [...paging, "q=A", "q=plan", "q=plan&q=visit", "Q=VIsiT", "status=active", "STATUS=bad",
    "status=completed", "q=visit&status=&limit=2", "external_link=foo", "namespace=foo&namespace=bar", "after=foo"]) {
    await send(records + "/workflows?" + query);
    await send(source + "/workflows?" + query);
  }

  // Parameter binding errors precede the profile-specific checks. Unrelated keys should not affect the route.
  for (const product of [path, products + "/" + randomUUID()]) {
    for (const profile of ["local", "human", "unknown"]) {
      const base = product + "/records/" + profile + "/";
      for (const endpoint of ["workflows", "workflows?offset=-1", "workflows?offset=bad", "workflows?after=abc",
        "workflows/visit/context", "workflows/fake/context", "events", "events?after=-1", "events?AFTER=3",
        "events?after=1&after=2", "events?after=9223372036854775808", "events?limit=x", "operations/start-draft",
        "operations/fake", "blobs/unknown", "documents/unknown/1", "documents/unknown/1?workflow_id=visit",
        "documents/unknown/1?workflow_id=missing", "documents/unknown/1?workflow_id=", "documents/unknown/1?WORKFLOW_ID=visit",
        "documents/unknown/1?workflow_id=missing&workflow_id=visit", "documents/unknown/1?workflow_id=visit&limit=x",
        "documents/unknown/abc?workflow_id=missing", "export", "events?namespace=", "events?NaMeSpace="]) {
        await send(base + endpoint);
      }
      for (const type of [undefined, " ", "bad", "approve"]) {
        await send(base + "commands?offset=x", "POST", { type });
      }
    }
  }

  const target = "dataset=" + "f".repeat(40) + "&source=clinic&workflow=plan";
  for (const endpoint of ["workflow", "workflow?dataset=bad", "workflow?" + target, "workflow?" + target.toUpperCase(),
    "document", "document?" + target, "document?" + target + "&doc=a&hash=b&revision=X",
    "document?" + target + "&doc=a&hash=b&REVISION=1", "document?" + target + "&doc=a&hash=b&revision=1&Revision=2"]) {
    await send(source + "/" + endpoint);
  }
  for (const query of ["ENVIRONMENT=wrong", "Recipient=who", "environment=qa", "environment=qa&environment=dev",
    "recipient=other&recipient=more", "recipient=&environment=qa", "environment=qa%20", "recipient=院方"]) {
    for (const endpoint of ["milestones", "items/" + card]) {
      await send(path + "/delivery/" + endpoint + "?" + query);
    }
  }
}
