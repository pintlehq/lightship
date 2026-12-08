//! Read-only relationships shown in Service and Deployment details.
use super::*;

#[derive(Clone)]
pub struct Member {
    pub label: String,
    pub pod: Option<Value>,
}
#[derive(Clone)]
pub struct Group {
    pub object: Value,
    pub label: String,
    pub members: Vec<Member>,
}
#[derive(Default, Clone)]
pub struct Relations {
    pub summary: Vec<String>,
    pub groups: Vec<Group>,
    pub pod_error: Option<String>,
}
fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn name(v: &Value) -> &str {
    v["metadata"]["name"].as_str().unwrap_or("—")
}
pub fn ports(v: &Value) -> String {
    list(&v["ports"])
        .map(|p| {
            format!(
                "{}/{}",
                p["port"]
                    .as_u64()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "all".into()),
                p["protocol"].as_str().unwrap_or("TCP")
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}
pub fn endpoint_counts(v: &Value) -> (usize, usize) {
    let endpoints = &v["endpoints"];
    (
        list(endpoints)
            .filter(|e| e["conditions"]["ready"] != false)
            .count(),
        list(endpoints).count(),
    )
}
fn endpoint_group(slice: Value, namespace: &str) -> Group {
    let (ready, total) = endpoint_counts(&slice);
    let label = format!(
        "{} · {} · {ready}/{total} ready · {}",
        name(&slice),
        slice["addressType"].as_str().unwrap_or("—"),
        ports(&slice)
    );
    let members = list(&slice["endpoints"])
        .map(|e| {
            let r = &e["targetRef"];
            let pod = (r["kind"] == "Pod"
                && r["apiVersion"].as_str().is_none_or(|v| v == "v1")
                && r["namespace"].as_str().unwrap_or(namespace) == namespace
                && r["name"].as_str().is_some_and(|n| {
                    !n.is_empty()
                        && n.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
                }))
            .then(|| json!({"metadata":{"namespace":namespace,"name":r["name"],"uid":r["uid"]}}));
            let addresses = list(&e["addresses"])
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            let conditions = ["ready", "serving", "terminating"]
                .map(|key| {
                    format!(
                        "{key} {}",
                        e["conditions"][key]
                            .as_bool()
                            .map(|v| v.to_string())
                            .unwrap_or_else(|| "unknown".into())
                    )
                })
                .join(" · ");
            Member {
                label: format!(
                    "{addresses} · {conditions}{}",
                    pod.as_ref()
                        .map(|p| format!(" · {}", name(p)))
                        .unwrap_or_default()
                ),
                pod,
            }
        })
        .collect();
    Group {
        object: slice,
        label,
        members,
    }
}
fn owned(child: &Value, parent: &Value) -> bool {
    child["metadata"]["namespace"] == parent["metadata"]["namespace"]
        && parent["metadata"]["uid"].as_str().is_some_and(|uid| {
            !uid.is_empty()
                && list(&child["metadata"]["ownerReferences"])
                    .any(|r| r["controller"] == true && r["uid"] == uid)
        })
}
fn template(v: &Value) -> Value {
    let mut t = v["spec"]["template"].clone();
    if let Some(labels) = t
        .pointer_mut("/metadata/labels")
        .and_then(Value::as_object_mut)
    {
        labels.remove("pod-template-hash");
    }
    t
}
fn rollout(deployment: &Value, mut sets: Vec<Value>, pods: Vec<Value>) -> Relations {
    let s = &deployment["status"];
    let mut summary = vec![format!(
        "Desired {}   Updated {}   Ready {}   Available {}",
        deployment["spec"]["replicas"].as_u64().unwrap_or(1),
        s["updatedReplicas"].as_u64().unwrap_or(0),
        s["readyReplicas"].as_u64().unwrap_or(0),
        s["availableReplicas"].as_u64().unwrap_or(0)
    )];
    summary.extend(list(&s["conditions"]).map(|condition| {
        let mut label = format!(
            "{} {}",
            condition["type"].as_str().unwrap_or("—"),
            condition["status"].as_str().unwrap_or("—")
        );
        for field in ["reason", "message"] {
            if let Some(detail) = condition[field].as_str().filter(|s| !s.is_empty()) {
                label.push_str(" · ");
                label.push_str(detail);
            }
        }
        label
    }));
    sets.retain(|rs| owned(rs, deployment));
    sets.sort_by(|a, b| {
        a["metadata"]["creationTimestamp"]
            .as_str()
            .cmp(&b["metadata"]["creationTimestamp"].as_str())
            .then(name(a).cmp(name(b)))
    });
    let wanted = template(deployment);
    let current = sets
        .iter()
        .position(|rs| !wanted.is_null() && template(rs) == wanted);
    let groups = sets
        .into_iter()
        .enumerate()
        .map(|(i, rs)| {
            let images = list(&rs["spec"]["template"]["spec"]["containers"])
                .filter_map(|c| c["image"].as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let label = format!(
                "{} · {} · rev {} · {}/{} ready · {images}",
                name(&rs),
                if Some(i) == current {
                    "Current"
                } else {
                    "Previous"
                },
                rs["metadata"]["annotations"]["deployment.kubernetes.io/revision"]
                    .as_str()
                    .unwrap_or("—"),
                rs["status"]["readyReplicas"].as_u64().unwrap_or(0),
                rs["spec"]["replicas"].as_u64().unwrap_or(1)
            );
            let members = pods
                .iter()
                .filter(|p| owned(p, &rs))
                .map(|p| Member {
                    label: format!(
                        "{} · {} · {}/{} containers ready",
                        name(p),
                        p["status"]["phase"].as_str().unwrap_or("—"),
                        list(&p["status"]["containerStatuses"])
                            .filter(|c| c["ready"] == true)
                            .count(),
                        list(&p["spec"]["containers"]).count()
                    ),
                    pod: Some(p.clone()),
                })
                .collect();
            Group {
                object: rs,
                label,
                members,
            }
        })
        .collect();
    Relations {
        summary,
        groups,
        pod_error: None,
    }
}
impl Backend {
    pub fn relations(&self, id: &str, key: &str, seed: Value) -> Job<Relations> {
        let session = self.session(id);
        let spec = builtin(key);
        self.job(async move {
            let session = session?;
            let ns = seed["metadata"]["namespace"]
                .as_str()
                .filter(|n| !n.is_empty())
                .ok_or("Missing namespace")?;
            let current = session.json(&spec.item(&seed)).await?;
            details::same_uid(&seed, &current)?;
            if spec.key == "endpointslices" {
                return Ok(Relations {
                    pod_error: None,
                    summary: vec![],
                    groups: vec![endpoint_group(current, ns)],
                });
            }
            if spec.key == "services" {
                let service = name(&current);
                let selector = format!("kubernetes.io/service-name={service}");
                let (slices, _) = session
                    .list_scoped(&builtin("endpointslices"), Some(ns), Some(&selector), None)
                    .await?;
                Ok(Relations {
                    pod_error: None,
                    summary: vec![],
                    groups: slices
                        .into_iter()
                        .filter(|v| {
                            v["metadata"]["namespace"] == ns
                                && v["metadata"]["labels"]["kubernetes.io/service-name"] == service
                        })
                        .map(|s| endpoint_group(s, ns))
                        .collect(),
                })
            } else {
                let rs = builtin("replicasets");
                let pods = builtin("pods");
                let selector = current
                    .pointer("/spec/selector/matchLabels")
                    .and_then(Value::as_object)
                    .into_iter()
                    .flatten()
                    .filter_map(|(k, v)| v.as_str().map(|v| format!("{k}={v}")))
                    .collect::<Vec<_>>()
                    .join(",");
                let selector = (!selector.is_empty()).then_some(selector.as_str());
                let (sets, pods) = tokio::join!(
                    session.list_scoped(&rs, Some(ns), selector, None),
                    session.list_scoped(&pods, Some(ns), selector, None)
                );
                let (sets, _) = sets?;
                let (pods, pod_error) = match pods {
                    Ok((items, _)) => (items, None),
                    Err(e) => (vec![], Some(format!("Pods unavailable · {e}"))),
                };
                let mut relations = rollout(&current, sets, pods);
                relations.pod_error = pod_error;
                Ok(relations)
            }
        })
    }
    pub fn resolve_pod(&self, id: &str, seed: Value) -> Job<Value> {
        let session = self.session(id);
        self.job(async move {
            let pod = session?.json(&builtin("pods").item(&seed)).await?;
            details::same_uid(&seed, &pod)?;
            if pod["metadata"]["namespace"] != seed["metadata"]["namespace"]
                || name(&pod) != name(&seed)
            {
                return Err("Pod identity changed".into());
            }
            Ok(pod)
        })
    }
}
