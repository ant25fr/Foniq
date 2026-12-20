//! The proof that track chains never share what they write.
//!
//! `engine_chains` renders several tracks' chains at once through raw
//! pointers into the routing's node, edge and delay tables and into the
//! track table. That is sound only if the work of two chains never reaches
//! the same slot. `PreparedRouting::check_chain_disjointness` states each
//! fact that argument rests on and checks it when the routing is prepared,
//! off the audio thread, so a routing that breaks one is refused instead of
//! rendered.
//!
//! What a chain of channel `c` writes, and why no other chain writes it:
//! - the nodes of `chain_nodes[c]`: every node belongs to exactly one chain
//!   (the graph's order lists each node once and a node has one channel);
//! - `edge_samples[e]` and `edge_delays[e]` for each edge `e` in the
//!   `incoming` list of those nodes: an edge ends in one node, so it is in
//!   one `incoming` list only;
//! - `bypass_samples[n]` and `bypass_delays[n]` for each of its nodes `n`:
//!   indexed by node, so they follow the first point;
//! - the track bound to `c`: each channel gets its own track index.
//!
//! What it only reads: `from` nodes of its incoming edges. Planning
//! (`plan_chains`) lets a channel in only when every such edge starts in its
//! own chain, and this check adds that no edge starts where it ends, so the
//! node being written is never also the one being read.

use super::*;

impl PreparedRouting {
    /// Checks every fact the parallel chain render relies on; see the module
    /// documentation. Run once per prepared routing.
    pub(crate) fn check_chain_disjointness(&self) -> Result<(), String> {
        let nodes = self.graph.nodes.len();
        let edges = self.graph.edges.len();
        // The raw pointers index these tables by node and by edge.
        if self.nodes.len() != nodes
            || self.bypass_samples.len() != nodes
            || self.bypass_delays.len() != nodes
            || self.edge_samples.len() != edges
            || self.compensation.delay_count() != edges
        {
            return Err("Routing tables do not match the graph".to_owned());
        }
        if self.chain_nodes.len() != self.channels.len() {
            return Err("Routing chains do not match the channels".to_owned());
        }
        // Each node is in exactly one chain, the one of its channel.
        let mut owner = vec![usize::MAX; nodes];
        for (channel, chain) in self.chain_nodes.iter().enumerate() {
            for &node in chain {
                let Some(slot) = owner.get_mut(node) else {
                    return Err("A chain lists a node outside the graph".to_owned());
                };
                if *slot != usize::MAX {
                    return Err("Two chains list the same node".to_owned());
                }
                if self.nodes[node].channel != channel {
                    return Err("A chain lists a node of another channel".to_owned());
                }
                *slot = channel;
            }
        }
        if owner.contains(&usize::MAX) {
            return Err("A node belongs to no chain".to_owned());
        }
        // Each edge ends in exactly one node's `incoming`, the node it names,
        // and never starts where it ends.
        let mut ends = vec![false; edges];
        for (node, prepared) in self.nodes.iter().enumerate() {
            for &edge in &prepared.incoming {
                let Some(seen) = ends.get_mut(edge) else {
                    return Err("A node takes an edge outside the graph".to_owned());
                };
                if std::mem::replace(seen, true) {
                    return Err("Two nodes take the same edge".to_owned());
                }
                let edge = self.graph.edges[edge];
                if edge.to != node {
                    return Err("A node takes an edge that ends elsewhere".to_owned());
                }
                if edge.from == edge.to || edge.from >= nodes {
                    return Err("An edge starts where it ends".to_owned());
                }
            }
        }
        if ends.contains(&false) {
            return Err("An edge ends in no node".to_owned());
        }
        // Each channel has its own track.
        let mut tracks = std::collections::HashSet::new();
        for channel in &self.channels {
            if let ChannelIndex::Track(index) = channel.binding {
                if !tracks.insert(index) {
                    return Err("Two channels share a track".to_owned());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use foniq_core::id::TrackId;
    use foniq_core::routing::RoutingChannel;

    fn track(id: TrackId) -> RoutingChannel {
        RoutingChannel {
            id,
            is_bus: false,
            effects: vec![],
            sends: vec![],
            output: None,
            midi_from: None,
        }
    }

    /// Tracks into a group, a send to a return, and an effect-free master.
    fn routing() -> Box<PreparedRouting> {
        let (a, b, group, ret) = (
            TrackId::new(),
            TrackId::new(),
            TrackId::new(),
            TrackId::new(),
        );
        let mut first = track(a);
        first.output = Some(group);
        first.sends = vec![ret];
        let mut second = track(b);
        second.output = Some(group);
        let mut bus = track(group);
        bus.is_bus = true;
        let mut returns = track(ret);
        returns.is_bus = true;
        PreparedRouting::prepare(&[first, second, bus, returns, track(TrackId::MASTER)], 64)
            .unwrap()
    }

    #[test]
    fn a_prepared_routing_passes() {
        assert_eq!(routing().check_chain_disjointness(), Ok(()));
    }

    #[test]
    fn a_node_listed_by_two_chains_is_refused() {
        let mut routing = routing();
        let node = routing.chain_nodes[0][0];
        routing.chain_nodes[1].push(node);
        assert!(routing.check_chain_disjointness().is_err());
    }

    #[test]
    fn a_node_in_the_chain_of_another_channel_is_refused() {
        let mut routing = routing();
        let node = routing.chain_nodes[0].pop().unwrap();
        routing.chain_nodes[1].push(node);
        assert!(routing.check_chain_disjointness().is_err());
    }

    #[test]
    fn an_edge_taken_by_two_nodes_is_refused() {
        let mut routing = routing();
        let (index, edge) = routing
            .nodes
            .iter()
            .enumerate()
            .find_map(|(index, node)| node.incoming.first().map(|&edge| (index, edge)))
            .unwrap();
        let other = (0..routing.nodes.len()).find(|&n| n != index).unwrap();
        routing.nodes[other].incoming.push(edge);
        assert!(routing.check_chain_disjointness().is_err());
    }

    #[test]
    fn an_edge_that_starts_where_it_ends_is_refused() {
        let mut routing = routing();
        let edge = routing.graph.edges[0].to;
        routing.graph.edges[0].from = edge;
        assert!(routing.check_chain_disjointness().is_err());
    }

    #[test]
    fn two_channels_on_one_track_are_refused() {
        let mut routing = routing();
        routing.channels[1].binding = routing.channels[0].binding;
        assert!(routing.check_chain_disjointness().is_err());
    }

    #[test]
    fn tables_shorter_than_the_graph_are_refused() {
        let mut routing = routing();
        routing.bypass_samples.pop();
        assert!(routing.check_chain_disjointness().is_err());
    }
}
