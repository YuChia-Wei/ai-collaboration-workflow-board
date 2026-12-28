import React from "react";
import { ProductBacklog } from "./ProductBacklog.jsx";
import { WorkflowBoard } from "./workflows/WorkflowBoard.jsx";
import { ProductDelivery } from "./delivery/ProductDelivery.jsx";
import { WorkRecords } from "./records/WorkRecords.jsx";
import { ProductCatalog } from "./external-sources/observation/ProductCatalog.jsx";
import { FixedCatalog } from "./external-sources/archive/FixedCatalog.jsx";
import { SourceReplicas } from "./external-sources/archive/SourceReplicas.jsx";

export const sections = [
  ["scrum", "需求看板", ProductBacklog, "tree", "Scrum"],
  ["workflows", "工作流", WorkflowBoard, "board", "Workflow"],
  ["delivery", "交付追蹤", ProductDelivery, "cube"],
  ["records", "工作紀錄", WorkRecords, "note"],
  ["catalog", "來源觀察", ProductCatalog, "search"],
  ["sources", "來源副本", SourceReplicas, "layers"],
  ["source-library", "固定來源目錄", FixedCatalog, "book"]
];

export function currentSection() {
  const selected = new URLSearchParams(location.search).get("board");
  return sections.find(([id]) => id === selected) || sections[0];
}

export function ProductWorkspace({product, canPlan}) {
  const [id, , View] = currentSection();
  return <View key={product.id + "/" + id} product={product} canPlan={canPlan}/>;
}
