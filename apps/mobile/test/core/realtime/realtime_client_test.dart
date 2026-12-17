import 'dart:async';

import 'package:edutracer/core/realtime/realtime_client.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:web_socket_channel/web_socket_channel.dart';

/// In-memory WebSocket: the test controls the server side.
class _FakeSocket implements WebSocketChannel {
  final server = StreamController<dynamic>();
  final client = StreamController<dynamic>();

  @override
  Stream<dynamic> get stream => server.stream;

  @override
  WebSocketSink get sink => _Sink(client);

  @override
  Future<void> get ready => Future.value();

  @override
  String? get protocol => null;

  @override
  int? get closeCode => null;

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);

  @override
  String? get closeReason => null;
}

class _Sink implements WebSocketSink {
  _Sink(this._c);

  final StreamController<dynamic> _c;

  @override
  void add(dynamic data) => _c.add(data);

  @override
  void addError(Object error, [StackTrace? stackTrace]) {}

  @override
  Future<void> addStream(Stream<dynamic> stream) => stream.forEach(add);

  @override
  Future<void> close([int? closeCode, String? closeReason]) async {}

  @override
  Future<void> get done => Future.value();
}

void main() {
  test('wsUri switches the scheme and path', () {
    expect(
      RealtimeClient.wsUri('http://10.0.2.2:8100').toString(),
      'ws://10.0.2.2:8100/v1/ws',
    );
    expect(
      RealtimeClient.wsUri('https://api.edutracer.app').toString(),
      'wss://api.edutracer.app/v1/ws',
    );
  });

  test('parses frames, sends the bearer token and reconnects', () async {
    final sockets = <_FakeSocket>[];
    final headers = <Map<String, String>>[];
    final client = RealtimeClient(
      uri: Uri.parse('ws://api.test/v1/ws'),
      accessToken: () async => 'access-${sockets.length + 1}',
      connect: (uri, h) {
        headers.add(h);
        final s = _FakeSocket();
        sockets.add(s);
        return s;
      },
    );
    addTearDown(client.dispose);
    final received = <RealtimeEvent>[];
    client.events.listen(received.add);

    await client.start();
    expect(headers.single['authorization'], 'Bearer access-1');
    sockets.first.server
      ..add('not json')
      ..add('{"type":"attendance.recorded","school_id":"s1","data":{"x":1}}');
    await Future<void>.delayed(Duration.zero);
    expect(received, [
      const RealtimeEvent('attendance.recorded', 's1', {'x': 1}),
    ]);

    // Server closes: the client reconnects after the first backoff (1 s).
    await sockets.first.server.close();
    await Future<void>.delayed(const Duration(milliseconds: 1200));
    expect(sockets, hasLength(2));
    expect(headers.last['authorization'], 'Bearer access-2');

    await client.stop();
    expect(client.isRunning, isFalse);
  });
}
