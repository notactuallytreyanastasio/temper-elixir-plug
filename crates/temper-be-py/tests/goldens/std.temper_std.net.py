from temper_core import (
    NetResponse as _NetResponse,
    TemperFuture as _TemperFuture,
    break_promise as _break_promise,
    new_unbound_promise as _new_unbound_promise,
    std_net_send as _std_net_send,
)

__all__ = ('NetRequest', 'get_if_none_match', 'response_etag', 'post_if_match')


class NetRequest:
    __slots__ = ('_url', '_method', '_body_content', '_body_mime_type')
    _url: str
    _method: str
    _body_content: str | None
    _body_mime_type: str | None

    def __init__(self, /, url: str) -> None:
        self._url = url
        self._method = 'GET'
        self._body_content = None
        self._body_mime_type = None

    def post(self, content: str, mime_type: str, /) -> None:
        self._method = 'POST'
        self._body_content = content
        self._body_mime_type = mime_type

    def send(self, /) -> _TemperFuture[_NetResponse]:
        return _std_net_send(self._url, self._method, self._body_content, self._body_mime_type)


def get_if_none_match(url: str, validator: str, /) -> _TemperFuture[_NetResponse]:
    result: _TemperFuture[_NetResponse] = _new_unbound_promise()
    _break_promise(result)
    return result


def response_etag(response: _NetResponse, /) -> str | None:
    return None


def post_if_match(url: str, content: str, mime_type: str, validator: str, /) -> _TemperFuture[_NetResponse]:
    result: _TemperFuture[_NetResponse] = _new_unbound_promise()
    _break_promise(result)
    return result
