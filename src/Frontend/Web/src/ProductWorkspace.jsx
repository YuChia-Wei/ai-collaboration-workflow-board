import React from "react";
import { ProductBacklog } from "./ProductBacklog.jsx";
import { WorkflowBoard } from "./workflows/WorkflowBoard.jsx";
import { WorkflowOperations } from "./workflows/WorkflowOperations.jsx";
import { ProductDelivery } from "./delivery/ProductDelivery.jsx";
import { WorkRecords } from "./records/WorkRecords.jsx";
import { ProductCatalog } from "./catalog/ProductCatalog.jsx";
import { FixedCatalog } from "./catalog/FixedCatalog.jsx";
import { SourceReplicas } from "./sources/SourceReplicas.jsx";

const sections = [
  ["scrum", "Scrum Board", ProductBacklog],
  ["workflows", "Workflow Board", WorkflowBoard],
  ["delivery", "交付與環境", ProductDelivery],
  ["records", "工作紀錄", WorkRecords],
  ["catalog", "來源觀察", ProductCatalog],
  ["sources", "來源副本", SourceReplicas],
  ["source-library", "固定來源目錄", FixedCatalog]
];

export function ProductWorkspace({product, canPlan}) {
  const selected = new URLSearchParams(location.search).get("board") || "scrum";
  const current = sections.find(([id]) => id === selected) || sections[0];
  const View = current[2];
  return <WorkflowOperations>
    <nav className="workspace-nav" aria-label="產品功能">
      {sections.map(([id, label]) => <a key={id} aria-current={id === current[0] ? "page" : undefined}
        href={"?board=" + id + "#" + encodeURIComponent(product.id)}>{label}</a>)}
    </nav>
    <View key={product.id + "/" + current[0]} product={product} canPlan={canPlan}/>
  </WorkflowOperations>;
}
